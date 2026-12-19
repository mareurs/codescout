//! The target branch: the branch finished work merges into. One resolver names it for the verbs
//! that read it (`box mv`, `box relayout`, the drift guard).
//!
//! Resolution order: the override `target` in table `[branch]` of `.codescout/box/roles.toml`;
//! else the branch `refs/remotes/origin/HEAD` names (the local branch of that name when it
//! exists, else `origin/<name>`); else none. With none, the verbs that read it stay off.

use std::cell::{Cell, OnceCell};
use std::collections::BTreeSet;
use std::fmt;
use std::path::Path;

use anyhow::Result;
use serde_json::json;

use super::commit::Git;
use super::{moves, roles};
use super::{BoxArgs, Outcome};
use crate::cli::hot_view::one_line;

/// Where the name of the target branch came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TargetSource {
    /// The `target` of table `[branch]` in `.codescout/box/roles.toml`.
    Override,
    /// `refs/remotes/origin/HEAD`.
    OriginHead,
}

impl fmt::Display for TargetSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            TargetSource::Override => "override",
            TargetSource::OriginHead => "origin/HEAD",
        })
    }
}

/// The branch finished work merges into, and where its name came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TargetBranch {
    /// A local branch name, or `origin/<name>` when only the remote branch exists.
    pub branch: String,
    pub source: TargetSource,
}

/// The remote the target is read from.
const REMOTE: &str = "origin";

/// The branch `refs/remotes/origin/HEAD` names, as a plain name (`dev`); `None` when the ref is
/// missing, is not a symbolic ref or points outside `refs/remotes/origin/`. The full ref is read:
/// `--short` answers `remotes/origin/dev` when a local branch `origin/dev` exists. An error is a
/// failure to start `git`.
fn origin_head_name(git: &Git) -> Result<Option<String>> {
    let out = git.run(&["symbolic-ref", "refs/remotes/origin/HEAD"], None)?;
    if !out.status.success() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let name = text
        .strip_prefix(&format!("refs/remotes/{REMOTE}/"))
        .map(str::to_string);
    Ok(name.filter(|n| !n.is_empty()))
}

/// The target branch of the repository at `root`; `None` when neither the override nor
/// `origin/HEAD` names one. An error is a roles file that exists and cannot be read or does not
/// parse (the answer would otherwise fall through to `origin/HEAD` as if the project had said
/// nothing), or a failure to start `git`.
pub(crate) fn resolve_target(root: &Path) -> Result<Option<TargetBranch>> {
    if let Some(branch) = roles::target_override(root)? {
        return Ok(Some(TargetBranch {
            branch,
            source: TargetSource::Override,
        }));
    }
    let git = Git::new(root);
    let Some(name) = origin_head_name(&git)? else {
        return Ok(None);
    };
    let local = git.succeeds(
        &[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{name}"),
        ],
        None,
    )?;
    let branch = if local {
        name
    } else {
        format!("{REMOTE}/{name}")
    };
    Ok(Some(TargetBranch {
        branch,
        source: TargetSource::OriginHead,
    }))
}

/// `Some(<the branch origin/HEAD names>)` when `t` is the override and `origin/HEAD` names another
/// branch; `None` otherwise, also when the repository has no `origin/HEAD`.
pub(crate) fn override_differs(root: &Path, t: &TargetBranch) -> Result<Option<String>> {
    if t.source != TargetSource::Override {
        return Ok(None);
    }
    let Some(name) = origin_head_name(&Git::new(root))? else {
        return Ok(None);
    };
    let same = t.branch == name || t.branch == format!("{REMOTE}/{name}");
    Ok((!same).then_some(name))
}

/// How the target reads in a line: `dev (origin/HEAD)`, `main (override)` or, when the override
/// is not the branch `origin/HEAD` names, `main (override; origin/HEAD is dev)`.
fn describe(root: &Path, t: &TargetBranch) -> String {
    match override_differs(root, t) {
        Ok(Some(head)) => format!("{} ({}; {REMOTE}/HEAD is {head})", t.branch, t.source),
        _ => format!("{} ({})", t.branch, t.source),
    }
}

/// The target as the `state:` line of the root view says it: `dev (origin/HEAD)`, or `none` when
/// nothing names one. The view says so once, so a session that sees no target knows the guard and
/// the `box mv` limit are off.
pub(super) fn state_text(root: &Path) -> String {
    match resolve_target(root) {
        Ok(Some(t)) => describe(root, &t),
        Ok(None) => "none".to_string(),
        Err(e) => format!("unknown ({e:#})"),
    }
}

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
}

/// The drift guard of one command in the checkout `root`: it refuses a box commit on a spent branch
/// ([`BranchGuard::spent_refusal`]) and says where the write goes ([`BranchGuard::say`]). A branch is
/// spent when it holds at least one commit outside `docs/boxes` since it left the target, and each of
/// them has a twin on the target: work that landed there as other commits, so the branch itself is
/// not merged again. One value serves a whole command, so git is asked once, and only when a write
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

/// The code commits of this branch when each of them has a twin on `target`; 0 when there is no
/// code commit, no merge base, or one commit without a proven twin.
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
    let ours = format!("{base}..HEAD");
    names.extend([ours.as_str(), "--"]);
    names.extend(CODE);
    let names = stdout_of("log", git.run(&names, None)?)?;
    let files: BTreeSet<&[u8]> = names
        .split(|b| *b == 0)
        .filter(|name| !name.is_empty())
        .collect();
    if files.is_empty() {
        return Ok(0);
    }
    let (commits, ours) = patch_ids(&git, &ours, &files)?;
    let (_, theirs) = patch_ids(&git, &format!("{base}..{target}"), &files)?;
    Ok(if all_twinned(commits, &ours, &theirs) {
        commits
    } else {
        0
    })
}

/// Whether each of `commits` commits, whose patch IDs are `ours`, has a twin among `theirs`. A
/// commit with no patch ID has no proven twin.
fn all_twinned(commits: usize, ours: &[String], theirs: &[String]) -> bool {
    let theirs: BTreeSet<&String> = theirs.iter().collect();
    commits > 0 && ours.len() == commits && ours.iter().all(|id| theirs.contains(id))
}

/// The commits of `range` that change one of `files` (paths from the top of the repository): how
/// many, and the zero-context patch ID of each that has one. Zero context, because the lines around
/// a change differ between a commit and its twin as soon as another edit landed beside it.
fn patch_ids(git: &Git, range: &str, files: &BTreeSet<&[u8]>) -> Result<(usize, Vec<String>)> {
    let mut args = vec!["log", "--no-merges", "--full-history", "--format=commit %H"];
    args.extend(["-p", "-U0", "--inter-hunk-context=0", "--full-index"]);
    args.extend(PLAIN_DIFF);
    args.extend([range, "--stdin"]);
    // The paths go through stdin, one a line: there is no limit on their number there. A name with
    // a line break cannot, and then both sides compare every code file.
    let mut paths = b"--\n".to_vec();
    if files.iter().any(|f| f.contains(&b'\n')) {
        for spec in CODE {
            paths.extend([spec.as_bytes(), b"\n"].concat());
        }
    } else {
        for file in files {
            paths.extend([b":(top,literal)", *file, b"\n"].concat());
        }
    }
    let log = stdout_of("log", git.run_input(&args, None, &paths)?)?;
    // Each line of a patch opens with another word or sign, so this one is the format's own.
    let commits = log
        .split(|b| *b == b'\n')
        .filter(|line| line.starts_with(b"commit "))
        .count();
    let ids = git.run_input(&["patch-id", "--stable"], None, &log)?;
    let ids = String::from_utf8_lossy(&stdout_of("patch-id", ids)?)
        .lines()
        .filter_map(|line| line.split(' ').next().map(str::to_string))
        .collect();
    Ok((commits, ids))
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

/// The usage of `codescout box target`, the answer of every spelling of its help.
pub(super) const USAGE: &str = concat!(
    "codescout box target [--json]\n",
    "  The branch finished work merges into: the `target` of table `[branch]` in\n",
    "  .codescout/box/roles.toml, else the branch refs/remotes/origin/HEAD names (the local branch\n",
    "  of that name when it exists, else origin/<name>), else none.\n",
    "  --json  {\"target\": <branch or null>, \"source\": \"override\" | \"origin/HEAD\" | null}\n",
);

/// Whether the call asks for the help of `target`: `--help` the parser took, or `--help` or `-h`
/// among the words after the key.
pub(super) fn asks_for_help(args: &BoxArgs) -> bool {
    args.key.as_deref() == Some("target")
        && (args.help
            || args
                .verb
                .iter()
                .chain(args.args.iter())
                .any(|a| super::is_help_word(a)))
}

/// `codescout box target`: the target branch and where its name came from. `args` are the words
/// after the key; the only one it knows is `--json`, and any other is refused.
pub(super) fn run(root: &Path, args: &[String], json: bool) -> Result<Outcome> {
    let (rest, json) = super::read::without_json(args, json);
    if let Some(word) = rest.first() {
        return Ok(super::not_done(
            json,
            &format!("target takes no argument but --json, got {word:?}"),
        ));
    }
    let target = match resolve_target(root) {
        Ok(target) => target,
        Err(e) => {
            return Ok(super::not_done(
                json,
                &format!("the target is unknown: {e:#}"),
            ))
        }
    };
    let stdout = match (&target, json) {
        (Some(t), true) => format!(
            "{}\n",
            json!({"target": t.branch, "source": t.source.to_string()})
        ),
        (None, true) => format!("{}\n", json!({"target": null, "source": null})),
        (Some(t), false) => format!("target: {}\n", describe(root, t)),
        (None, false) => format!(
            "target: none (no override in {}, no {REMOTE}/HEAD)\n",
            roles::ROLES_FILE
        ),
    };
    Ok(Outcome { code: 0, stdout })
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::commit::tests::{repo_with_readme, T};
    use super::*;
    use crate::cli::boxes::{evaluate, BoxArgs};

    /// A repository on `main` with a bare `origin` that holds the branch `dev`, whose `HEAD`
    /// names `dev`; `local_dev` makes the local branch `dev` too, `roles` writes the roles file.
    pub(in crate::cli::boxes) struct Fixture {
        pub(in crate::cli::boxes) t: T,
        _origin: tempfile::TempDir,
    }

    pub(in crate::cli::boxes) fn fixture(
        origin_head: bool,
        local_dev: bool,
        roles: Option<&str>,
    ) -> Fixture {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        let origin = tempfile::tempdir().unwrap();
        let bare = origin.path().to_str().unwrap().to_string();
        // No push: this module never pushes (`nothing_in_this_module_pushes` scans for the word).
        t.g(&["clone", "--bare", "-q", ".", &bare]);
        t.g(&["-C", &bare, "branch", "dev", "main"]);
        t.g(&["remote", "add", "origin", &bare]);
        t.g(&["fetch", "-q", "origin"]);
        // A fetch of a recent git makes `origin/HEAD` itself (`remote.origin.followRemoteHEAD`).
        if origin_head {
            t.g(&["remote", "set-head", "origin", "dev"]);
        } else {
            t.g(&["remote", "set-head", "origin", "-d"]);
        }
        if local_dev {
            t.g(&["branch", "dev"]);
        }
        if let Some(roles) = roles {
            t.write(".codescout/box/roles.toml", roles);
        }
        Fixture { t, _origin: origin }
    }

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
    // the branch spent; or no code commit at all does.
    #[test]
    fn a_code_commit_with_no_patch_id_is_unique() {
        let ids = |all: &[&str]| all.iter().map(|id| id.to_string()).collect::<Vec<_>>();
        assert!(all_twinned(2, &ids(&["a", "b"]), &ids(&["b", "a", "c"])));
        assert!(!all_twinned(3, &ids(&["a", "b"]), &ids(&["a", "b"])));
        assert!(!all_twinned(2, &ids(&["a", "b"]), &ids(&["a"])));
        assert!(!all_twinned(0, &[], &ids(&["a"])));
        assert!(!all_twinned(1, &[], &[]));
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

    // mutation: a name is passed as a pattern, or split at a space or a quote, so the commit of
    // that file is compared without it.
    #[test]
    fn a_file_with_any_name_is_compared() {
        for name in [":a \"b\" 'c'.txt", "x*.txt", "two\nlines.txt", "\u{e4}.txt"] {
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
        f.t.write(roles::ROLES_FILE, "[branch]\ntarget = \"no-such\"\n");
        assert_eq!(refusal_at(root), None);
        let said = said_at(root);
        assert!(
            said.contains("box: whether work is spent was not checked: git merge-base failed: "),
            "{said}"
        );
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

    fn the_verb(f: &Fixture, json: bool) -> crate::cli::boxes::Outcome {
        let args = BoxArgs {
            key: Some("target".into()),
            verb: None,
            args: Vec::new(),
            project: Some(f.t.repo.path().to_path_buf()),
            json,
            help: false,
            root_form: false,
        };
        evaluate(
            &args,
            f.t.repo.path(),
            chrono::NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
            Err("no binary in a unit test"),
        )
    }

    // mutation: `resolve_target` reads `origin/HEAD` before the override.
    #[test]
    fn the_override_wins_over_origin_head() {
        let f = fixture(true, true, Some("[branch]\ntarget = \"main\"\n"));
        let t = resolve_target(f.t.repo.path()).unwrap().unwrap();
        assert_eq!(t.branch, "main");
        assert_eq!(t.source, TargetSource::Override);
        assert_eq!(
            override_differs(f.t.repo.path(), &t).unwrap().as_deref(),
            Some("dev")
        );
    }

    // mutation: `resolve_target` returns the remote name even when the local branch exists.
    #[test]
    fn origin_head_names_the_local_branch() {
        let f = fixture(true, true, None);
        let t = resolve_target(f.t.repo.path()).unwrap().unwrap();
        assert_eq!(t.branch, "dev");
        assert_eq!(t.source, TargetSource::OriginHead);
        assert_eq!(override_differs(f.t.repo.path(), &t).unwrap(), None);
    }

    // mutation: `resolve_target` names the local branch without asking that it exists.
    #[test]
    fn origin_head_without_a_local_branch_names_the_remote() {
        let f = fixture(true, false, None);
        let t = resolve_target(f.t.repo.path()).unwrap().unwrap();
        assert_eq!(t.branch, "origin/dev");
        assert_eq!(t.source, TargetSource::OriginHead);
    }

    // mutation: `resolve_target` guesses `main` or `master` when nothing names the target.
    #[test]
    fn no_override_and_no_origin_head_is_none() {
        let f = fixture(false, true, None);
        assert_eq!(resolve_target(f.t.repo.path()).unwrap(), None);
    }

    // mutation: `resolve_target` strips `origin/` from the `--short` form of `origin/HEAD`, which
    // reads `remotes/origin/dev` when a local branch `origin/dev` exists.
    #[test]
    fn a_local_branch_named_origin_dev_does_not_change_what_origin_head_names() {
        let f = fixture(true, false, None);
        f.t.g(&["branch", "origin/dev"]);
        let t = resolve_target(f.t.repo.path()).unwrap().unwrap();
        assert_eq!(t.branch, "origin/dev");
        assert_eq!(t.source, TargetSource::OriginHead);
        f.t.g(&["branch", "dev"]);
        let t = resolve_target(f.t.repo.path()).unwrap().unwrap();
        assert_eq!(t.branch, "dev");
    }

    // mutation: a roles file that does not parse is read as "no override", so the answer falls
    // through to `origin/HEAD` (or to "none, no override") as if the project had said nothing.
    #[test]
    fn a_roles_file_that_does_not_parse_makes_the_target_unknown_and_says_why() {
        let f = fixture(true, true, Some("[branch\ntarget = \"main\"\n"));
        let root = f.t.repo.path();
        let err = resolve_target(root).unwrap_err().to_string();
        assert!(
            err.contains(".codescout/box/roles.toml does not parse"),
            "{err}"
        );
        let state = state_text(root);
        assert!(
            state.starts_with("unknown (.codescout/box/roles.toml does not parse"),
            "{state}"
        );
        for json in [false, true] {
            let out = the_verb(&f, json);
            assert_eq!(out.code, 2, "{out:?}");
            assert!(out.stdout.contains("the target is unknown"), "{out:?}");
            assert!(out.stdout.contains(".codescout/box/roles.toml"), "{out:?}");
            assert!(!out.stdout.contains("none"), "{out:?}");
        }
        // Without an origin/HEAD the answer is the same, not "none".
        let bare = fixture(false, true, Some("[branch\n"));
        assert!(resolve_target(bare.t.repo.path()).is_err());
    }

    // mutation: `is_uninitialized_box_read` does not exempt `target`, so `box target --json` is
    // refused with "no boxes in this repository" in a repository that has none.
    #[test]
    fn target_json_is_not_refused_in_a_repository_with_no_boxes() {
        let dir = tempfile::tempdir().unwrap();
        let call = |key: &str| BoxArgs {
            key: Some(key.into()),
            verb: None,
            args: Vec::new(),
            project: None,
            json: true,
            help: false,
            root_form: false,
        };
        assert!(!crate::cli::boxes::is_uninitialized_box_read(
            &call("target"),
            dir.path()
        ));
        // The same call under a key that reads boxes is refused: the exemption is for `target` only.
        assert!(crate::cli::boxes::is_uninitialized_box_read(
            &call("changes"),
            dir.path()
        ));
    }

    // mutation: an override that equals the branch `origin/HEAD` names is reported as differing.
    #[test]
    fn an_override_that_matches_origin_head_does_not_differ() {
        let f = fixture(true, true, Some("[branch]\ntarget = \"dev\"\n"));
        let t = resolve_target(f.t.repo.path()).unwrap().unwrap();
        assert_eq!(t.source, TargetSource::Override);
        assert_eq!(override_differs(f.t.repo.path(), &t).unwrap(), None);
    }

    // mutation: the verb prints the source before the branch, or leaves the keys out of order.
    #[test]
    fn box_target_json_names_branch_and_source() {
        let f = fixture(true, true, None);
        let out = the_verb(&f, true);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "{\"target\":\"dev\",\"source\":\"origin/HEAD\"}\n"
        );
        let none = fixture(false, true, None);
        assert_eq!(
            the_verb(&none, true).stdout,
            "{\"target\":null,\"source\":null}\n"
        );
    }

    // mutation: the text answer drops the source, or says nothing of why there is no target.
    #[test]
    fn box_target_text_names_the_source_or_why_there_is_none() {
        let f = fixture(true, true, None);
        assert_eq!(the_verb(&f, false).stdout, "target: dev (origin/HEAD)\n");
        let none = fixture(false, true, None);
        assert_eq!(
            the_verb(&none, false).stdout,
            "target: none (no override in .codescout/box/roles.toml, no origin/HEAD)\n"
        );
        let differs = fixture(true, true, Some("[branch]\ntarget = \"main\"\n"));
        assert_eq!(
            the_verb(&differs, false).stdout,
            "target: main (override; origin/HEAD is dev)\n"
        );
    }

    // mutation: a request for the help of `target` runs the verb, or the usage is not the one help prints.
    #[test]
    fn box_target_help_is_its_usage() {
        let f = fixture(true, true, None);
        let args = BoxArgs {
            key: Some("target".into()),
            verb: None,
            args: Vec::new(),
            project: Some(f.t.repo.path().to_path_buf()),
            json: false,
            help: true,
            root_form: false,
        };
        let out = evaluate(
            &args,
            f.t.repo.path(),
            chrono::NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
            Err("no binary in a unit test"),
        );
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains(USAGE), "{}", out.stdout);
    }
}
