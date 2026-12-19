//! The drift guard: it refuses a box commit on a spent branch and says when a checkout is off the
//! target branch, or behind its box layout. Every command that writes a box makes one
//! [`BranchGuard`].

use std::cell::{Cell, OnceCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result};

use super::commit::Git;
use super::moves;
use super::target::resolve_target;
use crate::cli::hot_view::one_line;

/// Where a checkout stands against the target branch.
enum Place {
    /// No guard and no note: no target branch, `HEAD` on the target, or a detached `HEAD`.
    Quiet,
    /// The target cannot be told, for this reason.
    Unknown(String),
    /// On `branch`, which is not `target`.
    Off { branch: String, target: String },
}

/// What the spent check found.
enum Spent {
    No,
    /// Each of the branch's code commits, this many, has a twin on the target.
    Yes(usize),
    /// git failed, for this reason: no proof either way.
    Unchecked(String),
    /// The target names no commit here, so nothing can be compared with it.
    NoTarget,
}

/// The drift guard of one command in the checkout `root`: it refuses a box commit on a spent branch
/// ([`BranchGuard::spent_refusal`]) and says where the write goes ([`BranchGuard::say`]). A branch is
/// spent when at least one of its commits outside `docs/boxes` landed on the target as another
/// commit, and none of the rest is work the target lacks: the branch itself is not merged again. One value serves a whole command, so git is asked once, and only when a write
/// needs the answer.
pub(super) struct BranchGuard<'a> {
    root: &'a Path,
    place: OnceCell<Place>,
    spent: OnceCell<Spent>,
    /// A commit step gave the refusal, so no note repeats it.
    told: Cell<bool>,
}

impl<'a> BranchGuard<'a> {
    pub(super) fn new(root: &'a Path) -> BranchGuard<'a> {
        BranchGuard {
            root,
            place: OnceCell::new(),
            spent: OnceCell::new(),
            told: Cell::new(false),
        }
    }

    fn place(&self) -> &Place {
        self.place.get_or_init(|| place_of(self.root))
    }

    fn spent(&self, target: &str) -> &Spent {
        self.spent
            .get_or_init(|| match spent_commits(self.root, target) {
                Ok(0) => Spent::No,
                Ok(n) => Spent::Yes(n),
                Err(_) if !names_a_commit(self.root, target) => Spent::NoTarget,
                Err(e) => Spent::Unchecked(one_line(&e)),
            })
    }

    /// Why a box commit is refused here: the branch is spent, or the target cannot be told (an
    /// unknown target is not "no target"). `None` lets the commit go on, also when git cannot answer.
    pub(super) fn spent_refusal(&self) -> Option<String> {
        let why = self.refusal_text();
        self.told.set(self.told.get() || why.is_some());
        why
    }

    fn refusal_text(&self) -> Option<String> {
        let (branch, target) = match self.place() {
            Place::Quiet => return None,
            Place::Unknown(why) => {
                return Some(format!(
                    "the target branch is unknown: {why}; the write stays in the working tree; \
                     repair that, then file again"
                ))
            }
            Place::Off { branch, target } => (branch, target),
        };
        let Spent::Yes(n) = self.spent(target) else {
            return None;
        };
        let remedy = if is_linked(&Git::new(self.root)) {
            format!(
                "file the entry from the main checkout, or merge {branch} into {target} and remove \
                 this worktree"
            )
        } else {
            let local = target.strip_prefix("origin/").unwrap_or(target);
            format!("switch to {local}, then file again")
        };
        Some(format!(
            "{branch} is spent: its {n} code commit(s) are all on {target}; the write stays in the \
             working tree; {remedy}"
        ))
    }

    /// The notes of a write: the checkout is not on the target, the spent check did not run, and the
    /// layout is behind the target's (or a map cannot be read).
    pub(super) fn branch_notes(&self) -> Vec<String> {
        let Place::Off { branch, target } = self.place() else {
            return Vec::new();
        };
        if let (Spent::NoTarget, Some(why)) = (self.spent(target), self.unchecked()) {
            return vec![why];
        }
        let mut notes = vec![format!(
            "box: this checkout is on {branch}, not {target}; the entry travels with {branch}"
        )];
        notes.extend(self.unchecked());
        notes.extend(layout_note(self.root, target));
        notes
    }

    /// The note that the spent check could not run, and why; the commit went on.
    pub(super) fn unchecked(&self) -> Option<String> {
        let Place::Off { branch, target } = self.place() else {
            return None;
        };
        match self.spent(target) {
            Spent::Unchecked(why) => Some(format!(
                "box: whether {branch} is spent was not checked: {why}"
            )),
            Spent::NoTarget => Some(format!(
                "box: the target branch {target} names no commit here, so whether {branch} is spent \
                 was not checked"
            )),
            Spent::No | Spent::Yes(_) => None,
        }
    }

    /// Print the notes of a write on `out`. A refusal no commit step gave (the write is left to a
    /// commit line) takes the place of the first note: the entry does not travel anywhere.
    pub(super) fn say(&self, out: &mut dyn std::io::Write) {
        let mut notes = self.branch_notes();
        if let Some(why) = self.refusal_text() {
            notes.drain(..notes.len().min(1));
            if !self.told.replace(true) {
                notes.insert(0, format!("box: {why}"));
            }
        }
        for note in notes {
            let _ = writeln!(out, "{note}");
        }
    }
}

/// Where the checkout `root` stands against its target branch.
fn place_of(root: &Path) -> Place {
    let target = match resolve_target(root) {
        Ok(None) => return Place::Quiet,
        Ok(Some(t)) => Ok(t.branch),
        Err(e) => Err(one_line(&e)),
    };
    let head = Git::new(root).run(&["symbolic-ref", "--quiet", "HEAD"], None);
    let Ok(head) = head.map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string()) else {
        return Place::Quiet;
    };
    let Some(branch) = head.strip_prefix("refs/heads/") else {
        return Place::Quiet;
    };
    match target {
        Err(why) => Place::Unknown(why),
        Ok(t) if t == branch || t.strip_prefix("origin/") == Some(branch) => Place::Quiet,
        Ok(target) => Place::Off {
            branch: branch.to_string(),
            target,
        },
    }
}

/// Whether the checkout of `git` is a linked worktree: its git folder is not the common one. A
/// git that cannot say reads as the main checkout.
fn is_linked(git: &Git) -> bool {
    let folder = |flag: &str| {
        let out = git.run(&["rev-parse", flag], None).ok()?;
        let text = String::from_utf8(out.stdout).ok()?;
        let path = text.strip_suffix('\n')?;
        std::fs::canonicalize(git.root().join(path)).ok()
    };
    match (folder("--git-dir"), folder("--git-common-dir")) {
        (Some(own), Some(common)) => own != common,
        _ => false,
    }
}

/// Whether `target` names a commit in the repository at `root`.
fn names_a_commit(root: &Path, target: &str) -> bool {
    let commit = format!("{target}^{{commit}}");
    Git::new(root)
        .succeeds(&["rev-parse", "--verify", "--quiet", &commit], None)
        .unwrap_or(false)
}

/// The note on the layout: how many moves of the target this checkout lacks, or the map that
/// cannot be read (it is never taken for an empty one).
fn layout_note(root: &Path, target: &str) -> Option<String> {
    let theirs = match moves::moves_at(root, target) {
        Ok(theirs) => theirs,
        Err(e) => {
            return Some(format!(
                "box: the layout of {target} cannot be read: {}",
                one_line(&e)
            ))
        }
    };
    if theirs.is_empty() {
        return None;
    }
    let ours = match moves::read_map(root) {
        Ok(ours) => ours,
        Err(e) => {
            return Some(format!(
                "box: the layout of this branch cannot be read: {}",
                one_line(&e)
            ))
        }
    };
    let behind = theirs
        .iter()
        .filter(|t| !ours.iter().any(|o| o.id == t.id))
        .count();
    (behind > 0).then(|| {
        format!(
            "box: this branch's layout is {behind} move(s) behind {target}; run codescout box relayout"
        )
    })
}

/// The options that make the patches of two `git log` runs comparable whatever the user's git
/// configuration says, and name every path from the top of the repository.
const PLAIN_DIFF: [&str; 8] = [
    "--no-ext-diff",
    "--no-textconv",
    "--no-color",
    "--no-renames",
    "--no-relative",
    "--no-follow",
    "--no-show-signature",
    "--submodule=short",
];

/// Every file of the repository but the boxes of the project git runs in: the exclusion is read
/// from that folder, so a project below the top leaves out its own boxes and no others.
const CODE: [&str; 2] = [":(top)", ":(exclude)docs/boxes"];

/// The code commits of this branch when it is spent; 0 when it is not: no commit landed on `target`,
/// one has no proven twin there ([`paired`]), a merge holds code of its own, or there is no merge
/// base.
///
/// What the comparison cannot see: a landed commit that the target reverted later still counts as
/// landed; a squash of several commits reads as not spent; a branch rebased after its commits
/// landed reads as copies, so it is not spent; one line added at another place of a file still
/// matches.
fn spent_commits(root: &Path, target: &str) -> Result<usize> {
    let git = Git::new(root);
    let found = git.run(&["merge-base", "HEAD", target], None)?;
    if found.status.code() == Some(1) {
        return Ok(0);
    }
    let base = String::from_utf8_lossy(&stdout_of("merge-base", found)?)
        .trim()
        .to_string();
    let mut names = vec!["log", "--no-merges", "--full-history", "--format="];
    names.extend(["--name-only", "-z"]);
    names.extend(PLAIN_DIFF);
    let range = format!("{base}..HEAD");
    names.extend([range.as_str(), "--"]);
    names.extend(CODE);
    let names = stdout_of("log", git.run(&names, None)?)?;
    let files: BTreeSet<&[u8]> = names
        .split(|b| *b == 0)
        .filter(|name| !name.is_empty())
        .collect();
    if files.is_empty() {
        return Ok(0);
    }
    let ours = changes(&git, &range, &files)?;
    let theirs = changes(&git, &format!("{base}..{target}"), &files)?;
    let found = paired(&ours, &theirs);
    let spent = found.landed > 0 && found.unique == 0 && !merges_add_code(&git, &range)?;
    Ok(if spent { ours.len() } else { 0 })
}

/// Whether a merge commit of `range` holds code that none of its parents has: a conflict resolved by
/// hand, or an edit made before the merge was committed. `--cc` prints those hunks alone. With no
/// context, because two clean changes near each other would otherwise read as one hunk that is new.
fn merges_add_code(git: &Git, range: &str) -> Result<bool> {
    let mut args = vec!["log", "--merges", "--full-history", "--format="];
    args.extend(["--cc", "-p", "-U0", "--inter-hunk-context=0"]);
    args.extend(PLAIN_DIFF);
    args.extend([range, "--"]);
    args.extend(CODE);
    Ok(!stdout_of("log", git.run(&args, None)?)?.is_empty())
}

/// One commit: its patch ID, when it has one, and its committer date in seconds.
struct Change {
    id: Option<String>,
    at: i64,
}

/// What the commits of a branch are to the target.
#[derive(Default)]
struct Paired {
    /// Commits whose twin on the target is as new or newer: their change landed there.
    landed: usize,
    /// Commits whose twin is older: the branch took the change from the target.
    copies: usize,
    /// Commits with no twin of their own.
    unique: usize,
}

/// Pair each commit of `ours` with one commit of `theirs` that has its patch ID, landings first: a
/// copy never takes the twin of a landed commit. A commit with no patch ID has no proven twin.
fn paired(ours: &[Change], theirs: &[Change]) -> Paired {
    let mut by_id: BTreeMap<&str, (Vec<i64>, Vec<i64>)> = BTreeMap::new();
    let mut found = Paired::default();
    for c in ours {
        match &c.id {
            Some(id) => by_id.entry(id).or_default().0.push(c.at),
            None => found.unique += 1,
        }
    }
    for c in theirs {
        if let Some(sides) = c.id.as_deref().and_then(|id| by_id.get_mut(id)) {
            sides.1.push(c.at);
        }
    }
    for (mut mine, mut twins) in by_id.into_values() {
        mine.sort_unstable();
        twins.sort_unstable();
        // Both oldest first, each twin for the oldest commit that is left: the most landings.
        let mut landed = 0;
        for twin in &twins {
            if mine.get(landed).is_some_and(|at| at <= twin) {
                landed += 1;
            }
        }
        let copies = (mine.len() - landed).min(twins.len() - landed);
        found.landed += landed;
        found.copies += copies;
        found.unique += mine.len() - landed - copies;
    }
    found
}

/// The commits of `range` that change one of `files` (paths from the top of the repository), each
/// with its zero-context patch ID. Zero context, because the lines around a change differ between a
/// commit and its twin as soon as another edit landed beside it.
fn changes(git: &Git, range: &str, files: &BTreeSet<&[u8]>) -> Result<Vec<Change>> {
    let mut args = vec![
        "log",
        "--no-merges",
        "--full-history",
        "--format=commit %H %ct",
    ];
    args.extend(["-p", "-U0", "--inter-hunk-context=0", "--full-index"]);
    args.extend(PLAIN_DIFF);
    args.extend([range, "--stdin"]);
    // The paths go through stdin, one a line: there is no limit on their number there. A name with
    // a line break cannot, nor one that ends in a carriage return (git takes it for the line's
    // end), and then both sides compare every code file.
    let mut paths = b"--\n".to_vec();
    if files
        .iter()
        .any(|f| f.contains(&b'\n') || f.ends_with(b"\r"))
    {
        for spec in CODE {
            paths.extend([spec.as_bytes(), b"\n"].concat());
        }
    } else {
        for file in files {
            paths.extend([b":(top,literal)", *file, b"\n"].concat());
        }
    }
    let log = stdout_of("log", git.run_input(&args, None, &paths)?)?;
    // Verbatim: an ID that leaves white space out takes a line inside a block for the same line
    // after it.
    let mut ids = ids_of(git, "--verbatim", &log)?;
    // Each line of a patch opens with another word or sign, so this one is the format's own.
    log.split(|b| *b == b'\n')
        .filter_map(|line| line.strip_prefix(b"commit "))
        .map(|line| {
            let line = String::from_utf8_lossy(line);
            let (sha, at) = line.split_once(' ').unwrap_or((&line, ""));
            Ok(Change {
                id: ids.remove(sha),
                at: at.parse().context("git log gives no committer date")?,
            })
        })
        .collect()
}

/// The patch IDs `git patch-id <option>` gives the patches of `log`, by commit.
fn ids_of(git: &Git, option: &str, log: &[u8]) -> Result<BTreeMap<String, String>> {
    let out = git.run_input(&["patch-id", option], None, log)?;
    // git answers an option it does not know with its usage and this code.
    anyhow::ensure!(
        out.status.code() != Some(129),
        "git patch-id does not know {option}"
    );
    let ids = String::from_utf8_lossy(&stdout_of("patch-id", out)?)
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(id, sha)| (sha.to_string(), id.to_string()))
        .collect();
    Ok(ids)
}

/// The stdout of the run `out` of `git <verb>`, or an error with what git said.
fn stdout_of(verb: &str, out: std::process::Output) -> Result<Vec<u8>> {
    anyhow::ensure!(
        out.status.success(),
        "git {verb} failed: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(out.stdout)
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::roles;
    use super::super::target::tests::{fixture, Fixture};
    use super::*;

    /// git in the repository at `root`, with an identity and no hooks; its stdout, trimmed.
    pub(in crate::cli::boxes) fn git_at(root: &Path, args: &[&str]) -> String {
        let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.com"];
        all.extend([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ]);
        all.extend(args);
        let out = Git::new(root).run(&all, None).unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// Write `text` to `rel` and commit that file alone. The message names the branch, so the same
    /// change on two branches is two commits.
    fn commit_file(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        git_at(root, &["--literal-pathspecs", "add", "--", rel]);
        let on = git_at(root, &["rev-parse", "--abbrev-ref", "HEAD"]);
        git_at(root, &["commit", "-q", "-m", &format!("{on}: {rel}")]);
    }

    /// Nine lines; `changes` replaces the line of each number.
    fn lines(changes: &[(usize, &str)]) -> String {
        (1..=9)
            .map(|n| match changes.iter().find(|(at, _)| *at == n) {
                Some((_, text)) => format!("{text}\n"),
                None => format!("line {n}\n"),
            })
            .collect()
    }

    /// Give the repository at `root` (with a commit) the target `dev` through `origin/HEAD`, and
    /// leave it on the branch `work`, cut from `dev`. `code.txt` holds [`lines`] on both.
    fn branch_off(root: &Path) {
        git_at(
            root,
            &[
                "symbolic-ref",
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/dev",
            ],
        );
        commit_file(root, "code.txt", &lines(&[]));
        git_at(root, &["branch", "-f", "dev", "HEAD"]);
        git_at(root, &["checkout", "-q", "-b", "work"]);
    }

    /// [`branch_off`], then a code commit on `work` whose twin on `dev` has another line above it:
    /// another edit landed there first.
    pub(in crate::cli::boxes) fn spend(root: &Path) {
        branch_off(root);
        commit_file(root, "code.txt", &lines(&[(5, "fix")]));
        git_at(root, &["checkout", "-q", "dev"]);
        commit_file(root, "code.txt", &lines(&[(4, "other")]));
        commit_file(root, "code.txt", &lines(&[(4, "other"), (5, "fix")]));
        git_at(root, &["checkout", "-q", "work"]);
    }

    /// [`fixture`] after `make`.
    fn repo_after(make: fn(&Path)) -> Fixture {
        let f = fixture(false, false, None);
        make(f.t.repo.path());
        f
    }

    fn refusal_at(root: &Path) -> Option<String> {
        BranchGuard::new(root).spent_refusal()
    }

    fn said_at(root: &Path) -> String {
        let mut out = Vec::new();
        BranchGuard::new(root).say(&mut out);
        String::from_utf8(out).unwrap()
    }

    const OFF: &str = "box: this checkout is on work, not dev; the entry travels with work\n";

    // mutation: the IDs are taken with context lines, as `git cherry` takes them.
    #[test]
    fn a_branch_whose_code_commits_all_have_twins_is_spent() {
        let f = repo_after(spend);
        let root = f.t.repo.path();
        assert!(
            git_at(root, &["cherry", "dev", "work"]).starts_with("+ "),
            "git cherry does not see the twin"
        );
        let why = refusal_at(root).unwrap();
        assert!(
            why.starts_with("work is spent: its 1 code commit(s) are all on dev; "),
            "{why}"
        );
        assert!(why.contains("the write stays in the working tree"), "{why}");
        // A box commit beside it changes nothing.
        commit_file(root, "docs/boxes/l/l/new.md", "x\n");
        assert!(refusal_at(root).unwrap().contains(" its 1 code commit(s)"));
    }

    // mutation: a branch with only box commits reads as "every code commit has a twin".
    #[test]
    fn a_branch_with_no_code_commit_is_not_spent() {
        let f = repo_after(branch_off);
        let root = f.t.repo.path();
        assert_eq!(refusal_at(root), None);
        commit_file(root, "docs/boxes/l/l/new.md", "x\n");
        assert_eq!(refusal_at(root), None);
    }

    // mutation: one twin is enough, or the last commit alone is compared.
    #[test]
    fn a_branch_with_one_unique_code_commit_is_not_spent() {
        let f = repo_after(spend);
        let root = f.t.repo.path();
        commit_file(root, "more.txt", "new\n");
        assert_eq!(refusal_at(root), None);
        // The unique commit is not the last one.
        git_at(root, &["checkout", "-q", "dev"]);
        commit_file(root, "third.txt", "third\n");
        git_at(root, &["checkout", "-q", "work"]);
        commit_file(root, "third.txt", "third\n");
        assert_eq!(refusal_at(root), None);
    }

    // mutation: the branch is compared with commits from before it left the target, so one that was
    // merged is spent.
    #[test]
    fn a_merged_branch_with_no_new_commit_is_not_spent() {
        let f = repo_after(branch_off);
        let root = f.t.repo.path();
        commit_file(root, "code.txt", &lines(&[(5, "fix")]));
        git_at(root, &["checkout", "-q", "dev"]);
        git_at(root, &["merge", "-q", "--no-ff", "--no-edit", "work"]);
        git_at(root, &["checkout", "-q", "work"]);
        assert_eq!(refusal_at(root), None);
    }

    // mutation: a commit with no patch ID is left out of the comparison, so the others alone make
    // the branch spent; or it has a twin in a commit of the target that has none either.
    #[test]
    fn a_code_commit_with_no_patch_id_is_unique() {
        let seen = |ids: &[Option<&str>]| -> Vec<Change> {
            let id = |id: &Option<&str>| id.map(str::to_string);
            ids.iter().map(|i| Change { id: id(i), at: 1 }).collect()
        };
        let got = paired(&seen(&[Some("a"), None]), &seen(&[Some("a"), None]));
        assert_eq!((got.landed, got.copies, got.unique), (1, 0, 1));
        let got = paired(
            &seen(&[Some("a"), Some("b")]),
            &seen(&[Some("b"), Some("a")]),
        );
        assert_eq!((got.landed, got.copies, got.unique), (2, 0, 0));
    }

    // mutation: two unrelated histories are an error, or spent.
    #[test]
    fn a_branch_with_no_merge_base_is_not_spent() {
        let f = repo_after(spend);
        let root = f.t.repo.path();
        git_at(root, &["checkout", "-q", "--orphan", "alone"]);
        git_at(root, &["commit", "-q", "-m", "alone"]);
        assert_eq!(refusal_at(root), None);
        assert!(!said_at(root).contains("not checked"), "{}", said_at(root));
    }

    // mutation: a detached `HEAD` is compared as a branch, or refused for an unknown target.
    #[test]
    fn a_detached_head_is_neither_refused_nor_noted() {
        let f = repo_after(spend);
        let root = f.t.repo.path();
        git_at(root, &["checkout", "-q", "--detach"]);
        assert_eq!(refusal_at(root), None);
        assert_eq!(said_at(root), "");
        assert_eq!(resolve_target(root).unwrap().unwrap().branch, "dev");
        f.t.write(roles::ROLES_FILE, "[branch\n");
        assert_eq!(refusal_at(root), None);
        assert_eq!(said_at(root), "");
    }

    fn map(ids: &[&str]) -> String {
        ids.iter()
            .map(|id| {
                format!(
                    "[[move]]\nid = \"{id}\"\nfrom = \"a/x\"\nto = \"b/x\"\ndate = \"2026-12-18\"\n"
                )
            })
            .collect()
    }

    /// Commit the map `text` of the project `dir` (empty, or with a final `/`) on `dev`.
    fn map_on_dev(root: &Path, dir: &str, text: &str) {
        git_at(root, &["checkout", "-q", "dev"]);
        commit_file(root, &format!("{dir}{}", moves::MOVES_FILE), text);
        git_at(root, &["checkout", "-q", "work"]);
    }

    // mutation: the note counts every record of the target, or leaves one of the two lines out.
    #[test]
    fn notes_say_off_target_and_layout_behind() {
        let f = repo_after(branch_off);
        let root = f.t.repo.path();
        assert_eq!(said_at(root), OFF);
        map_on_dev(root, "", &map(&["a", "b", "c"]));
        let behind = |n: usize| {
            format!("{OFF}box: this branch's layout is {n} move(s) behind dev; run codescout box relayout\n")
        };
        assert_eq!(said_at(root), behind(3));
        f.t.write(moves::MOVES_FILE, &map(&["a"]));
        assert_eq!(said_at(root), behind(2));
        f.t.write(moves::MOVES_FILE, &map(&["a", "b", "c"]));
        assert_eq!(said_at(root), OFF);
    }

    // mutation: a map that does not parse is read as an empty one, so the note says nothing.
    #[test]
    fn an_unreadable_target_map_is_named_in_the_notes() {
        let f = repo_after(branch_off);
        let root = f.t.repo.path();
        map_on_dev(root, "", "[[move]\n");
        let said = said_at(root);
        assert!(
            said.starts_with(&format!(
                "{OFF}box: the layout of dev cannot be read: docs/boxes/moves.toml"
            )),
            "{said}"
        );
        assert_eq!(said.lines().count(), 2, "{said}");
        // The same for the map of this checkout.
        map_on_dev(root, "", &map(&["a"]));
        f.t.write(moves::MOVES_FILE, "[[move]\n");
        let said = said_at(root);
        assert!(
            said.contains("box: the layout of this branch cannot be read: docs/boxes/moves.toml"),
            "{said}"
        );
    }

    // mutation: the map of the target is read from the top of the repository.
    #[test]
    fn a_target_map_of_a_project_in_a_subdirectory_is_read() {
        let f = repo_after(branch_off);
        let root = f.t.repo.path();
        commit_file(root, "sub/x.txt", "x\n");
        map_on_dev(root, "sub/", &map(&["a"]));
        let said = said_at(&root.join("sub"));
        assert!(
            said.contains("box: this branch's layout is 1 move(s) behind dev;"),
            "{said}"
        );
        assert_eq!(said_at(root), OFF, "the map of another project");
    }

    // mutation: the code commits are the ones below the project folder, so a branch with unique
    // code elsewhere in the repository is spent; or the boxes of another project are left out too.
    #[test]
    fn code_outside_the_project_folder_counts() {
        let f = repo_after(branch_off);
        let top = f.t.repo.path();
        for branch in ["dev", "work"] {
            git_at(top, &["checkout", "-q", branch]);
            commit_file(top, "sub/in.txt", "in\n");
        }
        let root = top.join("sub");
        assert!(refusal_at(&root).is_some(), "spent before the unique code");
        commit_file(top, "sub/docs/boxes/l/l/e.md", "own box\n");
        assert!(refusal_at(&root).is_some(), "its own boxes are no code");
        commit_file(top, "outside.txt", "out\n");
        assert_eq!(refusal_at(&root), None);
        git_at(top, &["reset", "-q", "--hard", "HEAD~1"]);
        assert!(refusal_at(&root).is_some());
        commit_file(top, "docs/boxes/l/l/e.md", "another project\n");
        assert_eq!(refusal_at(&root), None);
    }

    /// On `work`: merge `dev`, which conflicts on line 1 of `code.txt`, and commit `text` as the
    /// result of the merge.
    fn merge_by_hand(root: &Path, text: &str) {
        let merge = Git::new(root).run(&["merge", "--no-commit", "dev"], None);
        assert!(!merge.unwrap().status.success(), "the merge conflicts");
        std::fs::write(root.join("code.txt"), text).unwrap();
        git_at(root, &["add", "code.txt"]);
        git_at(root, &["commit", "-q", "-m", "merge by hand"]);
    }

    /// On `dev`: land line 5 as `fix`, with line 1 as `one`; back to `work`.
    fn land_the_fix(root: &Path, one: &str) {
        git_at(root, &["checkout", "-q", "dev"]);
        commit_file(root, "code.txt", &lines(&[(1, one), (5, "fix")]));
        git_at(root, &["checkout", "-q", "work"]);
    }

    // mutation: merge commits are left out of the check, so code written while a merge was resolved
    // is lost with the branch.
    #[test]
    fn a_merge_with_code_of_its_own_is_unique() {
        let f = repo_after(branch_off);
        let root = f.t.repo.path();
        for branch in ["dev", "work"] {
            git_at(root, &["checkout", "-q", branch]);
            commit_file(root, "code.txt", &lines(&[(1, branch)]));
        }
        merge_by_hand(root, &lines(&[(1, "dev"), (9, "glue()")]));
        commit_file(
            root,
            "code.txt",
            &lines(&[(1, "dev"), (5, "fix"), (9, "glue()")]),
        );
        // Both plain commits of the branch land; `glue()` does not.
        git_at(root, &["checkout", "-q", "dev"]);
        commit_file(root, "code.txt", &lines(&[(1, "line 1")]));
        commit_file(root, "code.txt", &lines(&[(1, "work")]));
        commit_file(root, "code.txt", &lines(&[(1, "dev")]));
        git_at(root, &["checkout", "-q", "work"]);
        land_the_fix(root, "dev");
        assert_eq!(refusal_at(root), None);
    }

    // mutation: a file added in a merge that has no conflict is not seen; or the merges are asked
    // for the project folder alone.
    #[test]
    fn a_file_added_in_a_merge_is_unique() {
        for name in ["new.txt", "sub/new.txt", "docs/boxes/l/l/new.md"] {
            let f = repo_after(branch_off);
            let root = f.t.repo.path();
            commit_file(root, "code.txt", &lines(&[(5, "fix")]));
            git_at(root, &["checkout", "-q", "dev"]);
            commit_file(root, "other.txt", "x\n");
            git_at(root, &["checkout", "-q", "work"]);
            git_at(root, &["merge", "-q", "--no-commit", "--no-ff", "dev"]);
            f.t.write(name, "x\n");
            git_at(root, &["add", name]);
            git_at(root, &["commit", "-q", "-m", "merge and more"]);
            land_the_fix(root, "line 1");
            assert_eq!(
                refusal_at(root).is_some(),
                name.starts_with("docs/boxes/"),
                "{name}"
            );
        }
    }

    // mutation: the result of a clean merge counts as code of the merge, so a branch that took the
    // target in is never spent.
    #[test]
    fn a_clean_merge_is_no_code_of_the_branch() {
        // The two sides change lines this far apart; nearer ones conflict.
        for theirs in [7, 8, 9] {
            let f = repo_after(branch_off);
            let root = f.t.repo.path();
            commit_file(root, "code.txt", &lines(&[(5, "fix")]));
            git_at(root, &["checkout", "-q", "dev"]);
            commit_file(root, "code.txt", &lines(&[(theirs, "theirs")]));
            git_at(root, &["checkout", "-q", "work"]);
            git_at(root, &["merge", "-q", "--no-edit", "dev"]);
            git_at(root, &["checkout", "-q", "dev"]);
            commit_file(root, "code.txt", &lines(&[(5, "fix"), (theirs, "theirs")]));
            git_at(root, &["checkout", "-q", "work"]);
            assert!(refusal_at(root).is_some(), "line {theirs}");
        }
    }

    // mutation: the patch IDs are compared as a set, so one landed commit stands for two.
    #[test]
    fn one_twin_serves_one_commit() {
        let f = repo_after(branch_off);
        let root = f.t.repo.path();
        let add = |after: &[usize]| {
            (1..=9)
                .map(|n| match after.contains(&n) {
                    true => format!("line {n}\nlog()\n"),
                    false => format!("line {n}\n"),
                })
                .collect::<String>()
        };
        commit_file(root, "code.txt", &add(&[2]));
        commit_file(root, "code.txt", &add(&[2, 7]));
        git_at(root, &["checkout", "-q", "dev"]);
        commit_file(root, "code.txt", &add(&[2]));
        git_at(root, &["checkout", "-q", "work"]);
        assert_eq!(refusal_at(root), None);
        git_at(root, &["checkout", "-q", "dev"]);
        commit_file(root, "code.txt", &add(&[2, 7]));
        git_at(root, &["checkout", "-q", "work"]);
        assert!(refusal_at(root).unwrap().contains(" its 2 code commit(s)"));
    }

    /// [`commit_file`] with the committer date `at` (seconds).
    fn commit_at(root: &Path, at: u32, rel: &str, text: &str) {
        commit_file(root, rel, text);
        let out = std::process::Command::new("git")
            .current_dir(root)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false", "commit", "-q"])
            .args(["--amend", "--no-edit", "--no-verify"])
            .env("GIT_COMMITTER_DATE", format!("@{at} +0000"))
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }

    /// Commit `text` as `rel` on `work` at `ours` and on `dev` at `theirs`; leave `work` out.
    fn twins(root: &Path, rel: &str, ours: u32, theirs: u32) {
        commit_at(root, ours, rel, "same\n");
        git_at(root, &["checkout", "-q", "dev"]);
        commit_at(root, theirs, rel, "same\n");
        git_at(root, &["checkout", "-q", "work"]);
    }

    // mutation: a commit copied from the target counts as one that landed there; or it counts as
    // unique, so a landed commit beside it does not make the branch spent.
    #[test]
    fn a_copy_from_the_target_is_neither_landed_nor_unique() {
        const DAY: u32 = 86_400;
        let day = |n: u32| 1_700_000_000 + n * DAY;
        let f = repo_after(branch_off);
        let root = f.t.repo.path();
        twins(root, "copied.txt", day(2), day(1));
        assert_eq!(refusal_at(root), None, "copies only");
        twins(root, "landed.txt", day(3), day(4));
        assert!(refusal_at(root).is_some(), "a copy and a landed commit");
        commit_at(root, day(5), "unique.txt", "x\n");
        assert_eq!(
            refusal_at(root),
            None,
            "a copy, a landed one and a unique one"
        );

        let f = repo_after(branch_off);
        let root = f.t.repo.path();
        twins(root, "copied.txt", day(2), day(1));
        commit_at(root, day(5), "unique.txt", "x\n");
        assert_eq!(refusal_at(root), None, "a copy and a unique commit");
        // One second on both sides is a landing.
        let f = repo_after(branch_off);
        twins(f.t.repo.path(), "landed.txt", day(1), day(1));
        assert!(refusal_at(f.t.repo.path()).is_some(), "equal dates");
    }

    // mutation: a twin goes to the first commit that asks, so a copy takes the twin of a landed
    // commit; or one twin serves a landing and a copy.
    #[test]
    fn a_twin_serves_a_landing_before_a_copy() {
        let seen = |dates: &[i64]| -> Vec<Change> {
            let id = || Some("a".to_string());
            dates
                .iter()
                .map(|at| Change { id: id(), at: *at })
                .collect()
        };
        for (ours, theirs, count) in [
            (&[5, 1][..], &[3, 2][..], (1, 1, 0)),
            (&[1, 5][..], &[3][..], (1, 0, 1)),
            (&[1, 2][..], &[2, 3][..], (2, 0, 0)),
            (&[3, 1][..], &[1, 3][..], (2, 0, 0)),
            (&[4, 5][..], &[1][..], (0, 1, 1)),
            (&[][..], &[1][..], (0, 0, 0)),
        ] {
            let got = paired(&seen(ours), &seen(theirs));
            assert_eq!(
                (got.landed, got.copies, got.unique),
                count,
                "{ours:?} {theirs:?}"
            );
        }
    }

    // mutation: the patch IDs leave white space out, so a line that moved into another block reads
    // as landed.
    #[test]
    fn a_line_at_another_indent_is_not_the_same_change() {
        let f = repo_after(branch_off);
        let root = f.t.repo.path();
        let base = "if a {\n    b();\n}\nc();\n";
        for branch in ["dev", "work"] {
            git_at(root, &["checkout", "-q", branch]);
            commit_file(root, "x.rs", base);
        }
        commit_file(root, "x.rs", "if a {\n    b();\n    log();\n}\nc();\n");
        git_at(root, &["checkout", "-q", "dev"]);
        commit_file(root, "x.rs", "if a {\n    b();\n}\nlog();\nc();\n");
        git_at(root, &["checkout", "-q", "work"]);
        assert_eq!(refusal_at(root), None);
    }

    // mutation: a git without the option gives no ID and no error, so every commit reads as unique
    // and nobody is told that the check did not run.
    #[test]
    fn a_git_without_the_patch_id_option_is_an_error() {
        let f = repo_after(spend);
        let git = Git::new(f.t.repo.path());
        let why = ids_of(&git, "--no-such-option", b"").unwrap_err();
        assert_eq!(
            one_line(&why),
            "git patch-id does not know --no-such-option"
        );
        assert!(ids_of(&git, "--verbatim", b"").unwrap().is_empty());
    }

    // mutation: a target that names no commit gives a line for each question asked of it.
    #[test]
    fn a_target_that_is_not_there_is_said_in_one_line() {
        let f = repo_after(spend);
        let root = f.t.repo.path();
        git_at(root, &["branch", "-q", "-D", "dev"]);
        git_at(root, &["update-ref", "-d", "refs/remotes/origin/dev"]);
        let why = "box: the target branch origin/dev names no commit here, so whether work is \
                   spent was not checked\n";
        assert_eq!(refusal_at(root), None);
        assert_eq!(said_at(root), why);
        // `box flush` prints this note alone.
        let note = BranchGuard::new(root).unchecked().unwrap();
        assert_eq!(format!("{note}\n"), why);
    }

    // mutation: a name is passed as a pattern, or split at a space or a quote, so the commit of
    // that file is compared without it.
    #[test]
    fn a_file_with_any_name_is_compared() {
        for name in [
            ":a \"b\" 'c'.txt",
            "x*.txt",
            "two\nlines.txt",
            "cr.txt\r",
            "\u{e4}.txt",
        ] {
            let f = repo_after(branch_off);
            let root = f.t.repo.path();
            for branch in ["dev", "work"] {
                git_at(root, &["checkout", "-q", branch]);
                commit_file(root, name, "same\n");
            }
            assert!(refusal_at(root).is_some(), "{name:?}");
            commit_file(root, name, "other\n");
            assert_eq!(refusal_at(root), None, "{name:?}");
        }
    }

    // mutation: a name is passed as a pattern, so the twin is compared with a file beside it that
    // the branch does not touch.
    #[test]
    fn a_name_with_a_star_is_no_pattern() {
        let f = repo_after(branch_off);
        let root = f.t.repo.path();
        commit_file(root, "x*.txt", "same\n");
        git_at(root, &["checkout", "-q", "dev"]);
        f.t.write("xy.txt", "beside\n");
        git_at(root, &["add", "xy.txt"]);
        commit_file(root, "x*.txt", "same\n");
        git_at(root, &["checkout", "-q", "work"]);
        assert!(refusal_at(root).is_some());
    }

    // mutation: the user's configuration changes the IDs of one side, or the text git prints.
    #[test]
    fn the_configuration_of_git_does_not_change_the_answer() {
        let f = repo_after(spend);
        let root = f.t.repo.path();
        for (key, value) in [
            ("diff.external", "false"),
            ("diff.interHunkContext", "9"),
            ("diff.renames", "copies"),
            ("diff.relative", "true"),
            ("color.ui", "always"),
            ("log.follow", "true"),
            ("log.showSignature", "true"),
            ("core.quotePath", "false"),
        ] {
            git_at(root, &["config", key, value]);
        }
        assert!(refusal_at(root).is_some());
        commit_file(root, "code.txt", &lines(&[(5, "fix"), (7, "unique")]));
        assert_eq!(refusal_at(root), None);
    }

    /// A linked worktree of the repository at `root`, on the branch `work`.
    fn linked(root: &Path) -> tempfile::TempDir {
        git_at(root, &["checkout", "-q", "dev"]);
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("w");
        git_at(
            root,
            &["worktree", "add", "-q", at.to_str().unwrap(), "work"],
        );
        dir
    }

    // mutation: the remedy of the main checkout is given in a linked worktree, where the target is
    // checked out elsewhere and git refuses to switch to it.
    #[test]
    fn the_remedy_in_a_linked_worktree_does_not_say_switch() {
        let f = repo_after(spend);
        let dir = linked(f.t.repo.path());
        let why = refusal_at(&dir.path().join("w")).unwrap();
        assert!(!why.contains("switch"), "{why}");
        assert!(
            why.ends_with(
                "the write stays in the working tree; file the entry from the main checkout, or \
                 merge work into dev and remove this worktree"
            ),
            "{why}"
        );
    }

    // mutation: `--git-dir` and `--git-common-dir` are compared as git prints them, one absolute
    // and one relative, so the main checkout (also from a subdirectory) reads as a linked worktree.
    #[test]
    fn the_remedy_in_the_main_checkout_says_switch() {
        let f = repo_after(spend);
        let root = f.t.repo.path();
        std::fs::create_dir_all(root.join("sub")).unwrap();
        for at in [root.to_path_buf(), root.join("sub")] {
            let why = refusal_at(&at).unwrap();
            assert!(
                why.ends_with(
                    "the write stays in the working tree; switch to dev, then file again"
                ),
                "{why}"
            );
        }
    }

    // mutation: a target that cannot be told is read as "no target", so there is no guard.
    #[test]
    fn an_unknown_target_refuses_the_commit_and_names_the_file() {
        let f = repo_after(branch_off);
        let root = f.t.repo.path();
        f.t.write(roles::ROLES_FILE, "[branch\n");
        let why = refusal_at(root).unwrap();
        assert!(why.contains(roles::ROLES_FILE), "{why}");
        assert!(why.contains("the write stays in the working tree"), "{why}");
        // A write that no commit step takes says it as its note.
        assert_eq!(said_at(root), format!("box: {why}\n"));
    }

    // mutation: the notes are printed on the target too, or `dev` is not the branch `origin/dev`.
    #[test]
    fn on_the_target_there_is_no_note() {
        let f = repo_after(spend);
        let root = f.t.repo.path();
        git_at(root, &["checkout", "-q", "dev"]);
        assert_eq!(refusal_at(root), None);
        assert_eq!(said_at(root), "");
        f.t.write(roles::ROLES_FILE, "[branch]\ntarget = \"origin/dev\"\n");
        assert_eq!(refusal_at(root), None);
        assert_eq!(said_at(root), "");
        let guard = BranchGuard::new(root);
        guard.say(&mut Vec::new());
        assert!(guard.spent.get().is_none(), "no `git log` runs");
    }

    // mutation: a repository that names no target gets a guard or a note.
    #[test]
    fn no_target_means_no_guard_and_no_note() {
        let f = repo_after(spend);
        let root = f.t.repo.path();
        git_at(root, &["symbolic-ref", "-d", "refs/remotes/origin/HEAD"]);
        assert_eq!(refusal_at(root), None);
        assert_eq!(said_at(root), "");
    }

    // mutation: a git call that fails refuses the commit, or goes on in silence.
    #[test]
    fn a_check_that_cannot_run_lets_the_commit_go_on_and_says_so() {
        let f = repo_after(spend);
        let root = f.t.repo.path();
        // The old text of the file is gone, so no patch of it can be made.
        let blob = git_at(root, &["rev-parse", "dev~2:code.txt"]);
        let (dir, name) = blob.split_at(2);
        std::fs::remove_file(root.join(".git/objects").join(dir).join(name)).unwrap();
        assert_eq!(refusal_at(root), None);
        let said = said_at(root);
        assert!(
            said.contains("box: whether work is spent was not checked: git log failed: "),
            "{said}"
        );
        assert_eq!(said.lines().count(), 2, "{said}");
    }

    // mutation: `say` repeats a refusal the commit step gave, or says the entry travels with a
    // branch it is not committed on.
    #[test]
    fn a_refusal_is_said_once() {
        let f = repo_after(spend);
        let root = f.t.repo.path();
        let said = said_at(root);
        assert!(said.starts_with("box: work is spent: "), "{said}");
        assert_eq!(said.lines().count(), 1, "{said}");
        let guard = BranchGuard::new(root);
        assert!(guard.spent_refusal().is_some());
        let mut out = Vec::new();
        guard.say(&mut out);
        assert_eq!(String::from_utf8(out).unwrap(), "");
    }
}
