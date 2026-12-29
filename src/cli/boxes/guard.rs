//! The drift guard: it refuses a box commit on a spent branch and says when a checkout is off the
//! target branch, or behind its box layout. Every command that writes a box makes one
//! [`BranchGuard`], tells it what it wrote, and asks it for the line that commits that.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::commit::Git;
use super::moves::{self, MoveRecord};
use super::new::{is_at_root, quoted_root};
use super::promote::quoted;
use super::record::{commit_line, commit_line_from};
use super::target::resolve_target;
use crate::cli::hot_view::one_line;
use crate::librarian::lifecycle::layout::BOXES_DIR;
use crate::util::path_security::is_linked_worktree;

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

/// How a path a write left in the working tree gets to the target.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    /// An entry: a new file is moved and committed there, a changed one is restored here and the
    /// verb runs again there ([`Redo`]).
    Entry,
    /// A shared file this write changed beside the entry (`.gitignore`, a readme): the change itself
    /// is carried over.
    Carried,
    /// A local file git ignores: it is moved and not committed.
    Hidden,
}

/// What makes the change of an entry again on the target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Redo {
    /// `codescout box <key> <words>`, whole.
    Line { key: String, words: Vec<String> },
    /// The verb `verb` on `entry` of the box `key`. The text of that call came from stdin or a file, so
    /// no line can hold it.
    Same {
        key: String,
        verb: String,
        entry: String,
    },
}

/// The drift guard of one command in the checkout `root`: it refuses a box commit on a spent branch
/// ([`BranchGuard::refusal`]) and says where the write goes ([`BranchGuard::say`]). A branch is
/// spent when at least one of its commits outside `docs/boxes` landed on the target as another
/// commit, and none of the rest is work the target lacks: the branch itself is not merged again.
/// One value serves a whole command, so git is asked once, and only when a write needs the answer.
pub(super) struct BranchGuard<'a> {
    root: &'a Path,
    place: OnceCell<Place>,
    spent: OnceCell<Spent>,
    /// The tracked files that differed from `HEAD` before the write; `None` when git was not asked
    /// or could not say.
    held: OnceCell<Option<BTreeSet<String>>>,
    left: RefCell<Vec<(String, Way)>>,
    /// What makes the change of each entry path again.
    redo: RefCell<Vec<(String, Redo)>>,
    /// The write can be made again whole on the target, when the target has the entry `source`.
    whole: RefCell<Option<Whole>>,
    /// The refusal was given whole, so nothing repeats the remedy.
    told: Cell<bool>,
}

/// A write that is undone here and made again on the target ([`BranchGuard::instead`]).
struct Whole {
    source: String,
    redo: Redo,
    /// The files the write moved, `(new, old)`: they go back, a file git holds to its old place
    /// here, any other one to its place in the checkout of the target.
    back: Vec<(String, String)>,
}

impl<'a> BranchGuard<'a> {
    pub(super) fn new(root: &'a Path) -> BranchGuard<'a> {
        BranchGuard {
            root,
            place: OnceCell::new(),
            spent: OnceCell::new(),
            held: OnceCell::new(),
            left: RefCell::default(),
            redo: RefCell::default(),
            whole: RefCell::default(),
            told: Cell::new(false),
        }
    }

    pub(super) fn root(&self) -> &'a Path {
        self.root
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

    /// Call it before a verb that changes a file which can exist already writes: on a spent branch
    /// the remedy restores a changed file, and must know which ones held earlier changes.
    pub(super) fn before_write(&self) {
        if self.refuses() {
            self.held.get_or_init(|| changed_files(self.root).ok());
        }
    }

    /// [`BranchGuard::before_write`] for a caller that knows no file held other changes.
    pub(super) fn nothing_held(&self) {
        let _ = self.held.set(Some(BTreeSet::new()));
    }

    /// The command wrote these entry files.
    pub(super) fn wrote<S: AsRef<str>>(&self, rels: &[S]) {
        for rel in rels {
            self.leave(rel.as_ref(), Way::Entry);
        }
    }

    /// The command changed the shared file `rel` beside its entry.
    pub(super) fn carries(&self, rel: &str) {
        self.leave(rel, Way::Carried);
    }

    /// The command made the local file `rel`, which git ignores.
    pub(super) fn hides(&self, rel: &str) {
        self.leave(rel, Way::Hidden);
    }

    fn leave(&self, rel: &str, way: Way) {
        let mut left = self.left.borrow_mut();
        if !left.iter().any(|(r, _)| r == rel) {
            left.push((rel.to_string(), way));
        }
    }

    /// What makes the change of the entry `rel` again, for the remedy.
    pub(super) fn again(&self, rel: &str, redo: Redo) {
        let mut all = self.redo.borrow_mut();
        let pair = (rel.to_string(), redo);
        if !all.contains(&pair) {
            all.push(pair);
        }
    }

    /// The whole write is made again by `redo` on the target when the target has the entry `source`
    /// and git said that no path of the write held other changes here: what the write changed is
    /// restored, what it made is removed, and the files it moved (`back`, `(new, old)`) move back.
    /// Otherwise the remedy takes the files over as they are.
    pub(super) fn instead(&self, source: &str, redo: Redo, back: Vec<(String, String)>) {
        *self.whole.borrow_mut() = Some(Whole {
            source: source.to_string(),
            redo,
            back,
        });
    }

    /// Whether the file `rel` held changes before the write: `Some(false)` when git said no, `None`
    /// when nobody asked it.
    fn held_before(&self, rel: &str) -> Option<bool> {
        let below = format!("{rel}/");
        let held = self.held.get().and_then(Option::as_ref)?;
        Some(held.iter().any(|h| h == rel || h.starts_with(&below)))
    }

    /// Why a box commit is refused here, on one line and with no remedy: the branch is spent, or the
    /// target cannot be told (an unknown target is not "no target"). `None` lets the commit go on,
    /// also when git cannot answer.
    pub(super) fn cause(&self) -> Option<String> {
        match self.place() {
            Place::Quiet => None,
            Place::Unknown(why) => Some(format!("{UNKNOWN}: {why}")),
            Place::Off { branch, target } => match self.spent(target) {
                Spent::Yes(n) => Some(format!(
                    "{branch}{SPENT}its {n} code commit(s) are all on {target}"
                )),
                Spent::No | Spent::Unchecked(_) | Spent::NoTarget => None,
            },
        }
    }

    /// Change the advice of each stuck path to commit it by hand where that commit is refused. The
    /// advice is `; commit …`, or `, then commit the path …` after the `git diff` a reason sends the
    /// caller to read first; what comes before it stays, a commit subject with such words in it too.
    pub(super) fn settle_stuck(&self, stuck: &mut [(String, String)]) {
        if stuck.is_empty() {
            return;
        }
        let Some(cause) = self.cause() else { return };
        for (path, why) in stuck {
            let what = why
                .rsplit_once(", then commit the path ")
                .or_else(|| why.split_once("; commit "))
                .map(|(what, _)| what.to_string());
            if let Some(what) = what {
                *why = format!("{what}; {cause}: carry {path} to the target branch by hand");
            }
        }
    }

    pub(super) fn refuses(&self) -> bool {
        self.cause().is_some()
    }

    /// The short cause of a refusal, for a list of causes.
    pub(super) fn short_cause(&self) -> Option<&'static str> {
        self.cause()?;
        Some(match self.place() {
            Place::Unknown(_) => "target branch unknown",
            Place::Quiet | Place::Off { .. } => "branch spent",
        })
    }

    /// The refusal of a box commit, or `None`: the first line says why and names what is left in the
    /// working tree, the lines after it are the commands that take it to the target. A second call gives
    /// the cause alone: the remedy covers everything the command wrote, once.
    pub(super) fn refusal(&self) -> Option<String> {
        let cause = self.cause()?;
        if self.told.replace(true) {
            return Some(cause);
        }
        let left = self.left.borrow();
        let paths: Vec<&str> = left
            .iter()
            .filter(|(_, way)| *way != Way::Hidden)
            .map(|(rel, _)| rel.as_str())
            .collect();
        let named = match paths.is_empty() {
            true => "the write stays in the working tree".to_string(),
            false => format!("left in the working tree: {}", paths.join(", ")),
        };
        let Place::Off { target, .. } = self.place() else {
            return Some(format!(
                "{cause}; {named}; repair that file, then commit what is left"
            ));
        };
        let mut lines = vec![format!("{cause}; {named}")];
        lines.extend(self.remedy(target));
        Some(lines.join("\n"))
    }

    /// [`commit_line`] for the files `rels` the command wrote, or the refusal.
    pub(super) fn commit_line(
        &self,
        key: &str,
        verb: &str,
        entry: &str,
        rels: &[&str],
    ) -> Result<String, String> {
        self.wrote(rels);
        match self.refusal() {
            Some(why) => Err(why),
            None => commit_line(key, verb, entry, rels),
        }
    }

    /// The lines that take what is left to `target`: commands, and a comment for what no command can
    /// do without the loss of a text. With no checkout on the target, the first line adds a linked
    /// worktree on it, the write is committed there, and the last line removes it again: no
    /// checkout leaves its branch.
    fn remedy(&self, target: &str) -> Vec<String> {
        let git = Git::new(self.root);
        let local = target.strip_prefix("origin/").unwrap_or(target);
        let there = there(&git, self.root, local);
        let moved = moves_ahead(self.root, target);
        let at_root = std::env::current_dir().is_ok_and(|cwd| is_at_root(self.root, &cwd));
        let here = match at_root {
            true => "git".to_string(),
            false => format!("git -C {}", quoted_root(self.root)),
        };
        // A path of this checkout as a shell command outside git names it.
        let from = |rel: &str| match at_root {
            true => quoted(rel),
            false => quoted_root(&self.root.join(rel)),
        };
        let (mut first, mut steps, mut by_hand) = (Vec::new(), Vec::new(), Vec::new());
        let (mut restore, mut commit, mut folders) = (Vec::new(), Vec::new(), Vec::new());
        let (mut patch, mut lost, mut restored) = (Vec::new(), Vec::new(), Vec::new());
        // The files git ignores that stay in this checkout.
        let mut kept = Vec::new();
        let (dir, tmp, left) = match &there {
            There::Checkout(dir) => (dir.as_path(), None, false),
            There::Temporary { dir, tmp, left } => (dir.as_path(), Some(tmp.as_path()), *left),
            There::Nowhere => {
                return vec![format!(
                    "# take what is left to a checkout on {local} and commit it there"
                )]
            }
        };
        // Whether the place `rel` is free there. A new temporary worktree does not exist yet, so the
        // target branch says; a checkout (a left worktree too) may hold a file git does not, so its
        // folder says.
        let free = |rel: &str| match (tmp, left) {
            (Some(_), false) => !is_in(&git, target, rel),
            _ => !dir.join(rel).exists(),
        };
        // The remove of the temporary worktree deletes a file git ignores with no word, so such a
        // file stays here.
        let stays = |way: Way| tmp.is_some() && way == Way::Hidden;
        let kept_note = |rel: &str| format!("# git ignores {rel}, so it stays in this checkout");
        let all = self.whole.borrow();
        let back: &[(String, String)] = all.as_ref().map_or(&[], |w| &w.back);
        let whole = all.as_ref().filter(|w| {
            let clean = self.left.borrow().iter().all(|(rel, way)| {
                *way == Way::Hidden
                    || !is_in(&git, "HEAD", rel)
                    || self.held_before(rel) == Some(false)
            });
            clean && is_in(&git, target, &path_there(&w.source, &moved))
        });
        let mut remove = Vec::new();
        let mut back_folders: Vec<PathBuf> = Vec::new();
        for (rel, way) in self.left.borrow().iter() {
            let to = path_there(rel, &moved);
            let tracked = *way != Way::Hidden && is_in(&git, "HEAD", rel);
            if tracked {
                let said = match self.held_before(rel) {
                    Some(false) => None,
                    Some(true) => Some("held uncommitted changes before this write"),
                    None => Some("may hold changes from before this write"),
                };
                let moved_to = back.iter().find(|(_, old)| old == rel).map(|(new, _)| new);
                if let (Some(said), Some(new)) = (said, moved_to) {
                    by_hand.push(format!(
                        "# {rel} {said}; its text moved with the entry to {new}"
                    ));
                } else if let Some(said) = said {
                    by_hand.push(format!(
                        "# {rel} {said}: carry its changes to {local} by hand ({here} diff -- {})",
                        quoted(rel)
                    ));
                } else if whole.is_some() && moved_to.is_some() {
                    // The moved file comes back to this place below.
                } else if whole.is_some() {
                    restore.push(quoted(rel));
                    restored.push(rel.clone());
                } else if *way == Way::Carried {
                    commit.push(rel.clone());
                    patch.push(quoted(rel));
                } else {
                    restore.push(quoted(rel));
                    restored.push(rel.clone());
                    if !is_in(&git, target, &to) {
                        lost.push((rel.clone(), to));
                    }
                }
                continue;
            }
            if let Some(whole) = whole {
                // A file the write made goes; a file it moved goes back: one git holds to its place
                // here, any other one where the write that runs again on the target finds it.
                match whole.back.iter().find(|(new, _)| new == rel) {
                    Some((new, old)) => {
                        let to_old = path_there(old, &moved);
                        let dest = match () {
                            _ if is_in(&git, "HEAD", old) => self.root.join(old),
                            _ if stays(*way) => {
                                kept.push(kept_note(old));
                                self.root.join(old)
                            }
                            _ if free(&to_old) => dir.join(&to_old),
                            _ => self.root.join(old),
                        };
                        let folder = dest.parent().unwrap_or(self.root).to_path_buf();
                        if !back_folders.contains(&folder) {
                            steps.push(format!("mkdir -p -- {}", quoted_root(&folder)));
                            back_folders.push(folder);
                        }
                        steps.push(format!("mv -n -- {} {}", from(new), quoted_root(&dest)));
                    }
                    None if *way != Way::Hidden => remove.push(from(rel)),
                    None => {}
                }
                continue;
            }
            if stays(*way) {
                kept.push(kept_note(rel));
                continue;
            }
            if !free(&to) {
                by_hand.push(format!(
                    "# {to} is on {local} already: carry the text of {rel} there by hand"
                ));
                continue;
            }
            let dest = dir.join(&to);
            let folder = dest.parent().unwrap_or(dir).to_path_buf();
            if !folder.exists() && !folders.contains(&folder) {
                folders.push(folder);
            }
            steps.push(format!("mv -n -- {} {}", from(rel), quoted_root(&dest)));
            if *way != Way::Hidden {
                commit.push(to);
            }
        }
        if !folders.is_empty() {
            let all: Vec<String> = folders.iter().map(|f| quoted_root(f)).collect();
            steps.insert(0, format!("mkdir -p -- {}", all.join(" ")));
        }
        if !patch.is_empty() {
            let all = patch.join(" ");
            steps.push(format!(
                "{here} diff --binary -- {all} | git -C {} apply",
                quoted_root(dir)
            ));
            steps.push(format!("{here} restore -- {all}"));
        }
        let mut commit_it = None;
        if !commit.is_empty() {
            let rels: Vec<&str> = commit.iter().map(String::as_str).collect();
            let (key, entry) = filed_as(&commit);
            match commit_line(&key, "add", &entry, &rels) {
                Ok(line) => commit_it = Some(commit_line_from(&line, dir, Path::new(""), false)),
                Err(why) => by_hand.push(format!("# no commit line: {why}")),
            }
        }
        let mut start = Vec::new();
        if !restore.is_empty() {
            start.push(format!("{here} restore -- {}", restore.join(" ")));
        }
        if !remove.is_empty() {
            start.push(format!("rm -- {}", remove.join(" ")));
        }
        start.extend(steps);
        start.extend(commit_it);
        let chain = !start.is_empty();
        if chain {
            first.push(start.join(" && "));
        }
        if !restore.is_empty() {
            for (rel, to) in &lost {
                let entry = stem(rel);
                first.push(format!(
                    "# {to} is not on {local}: codescout box find {entry} names the box it is in \
                     there"
                ));
            }
            let known = lost.is_empty();
            let redo = self.redo.borrow();
            // The verb runs again for each restored entry; a whole write runs once, for all of it.
            let again: Vec<&Redo> = match whole {
                Some(whole) => vec![&whole.redo],
                None => redo
                    .iter()
                    .filter(|(rel, _)| restored.contains(rel))
                    .map(|(_, redo)| redo)
                    .collect(),
            };
            let mut ran = None;
            for redo in again {
                let line = redo.line(&moved, known);
                first.push(match line.strip_prefix("# ") {
                    Some(words) => format!("# in {}: {words}", dir.display()),
                    None => {
                        ran = ran.or(Some(redo));
                        format!("cd {} && {line}", quoted_root(dir))
                    }
                });
            }
            // A verb commits no changed entry, and the remove needs a clean worktree: the remedy
            // commits what the verbs left in the temporary worktree, which holds nothing else.
            if let (Some(redo), Some(_)) = (ran, tmp) {
                let (key, verb) = redo.named(&moved);
                let mut entries: Vec<String> = Vec::new();
                for entry in restored.iter().map(|rel| stem(rel)) {
                    if !entries.contains(&entry) {
                        entries.push(entry);
                    }
                }
                let entries = entries.join(" ");
                let message = quoted(&format!("docs(trackers): {key}: {verb} {entries}"));
                let there = format!("git -C {}", quoted_root(dir));
                first.push(format!(
                    "{there} add -A -- {BOXES_DIR} && {{ {there} diff --cached --quiet || {there} \
                     commit -m {message}; }}"
                ));
            }
        }
        // `sh -e` does not stop at a failure inside an `&&` chain, so a chain with a command after it
        // stops the run itself.
        let stop = |first: &mut Vec<String>| {
            if chain && first[1..].iter().any(|l| !l.starts_with("# ")) {
                first[0].push_str(" || exit 1");
            }
        };
        let Some(tmp) = tmp else {
            first.extend(by_hand);
            stop(&mut first);
            return first;
        };
        if first.is_empty() && by_hand.is_empty() {
            return kept;
        }
        // The remove names this checkout whole, because a re-run line before it went into the
        // worktree.
        let tmp_word = quoted_root(tmp);
        let by_hand_there = !by_hand.is_empty() || first.iter().any(|l| l.starts_with("# "));
        first.extend(by_hand);
        let remove = format!(
            "git -C {} worktree remove {tmp_word}",
            quoted_root(self.root)
        );
        first.push(match by_hand_there {
            true => format!(
                "# do the steps by hand in {tmp_word} and commit them there; then: {remove}"
            ),
            false => remove.clone(),
        });
        first.extend(kept);
        stop(&mut first);
        // The line that adds the worktree stands alone, so `sh -e` stops there when it cannot; a
        // worktree a stopped remedy left is taken as it is.
        let head = match left {
            false => vec![
                format!("{here} worktree add {tmp_word} {}", quoted(local)),
                format!("# if a line fails, what moved is in {tmp_word}: commit it there, then {remove} (never --force)"),
            ],
            true => vec![format!(
                "# {tmp_word} is left on {local} by a remedy that stopped: commit what it holds there, then {remove} (never --force)"
            )],
        };
        first.splice(0..0, head);
        first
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

    /// Print the notes of a write on `out`. A refusal that no answer gave takes the place of the
    /// first note: the entry does not travel anywhere.
    pub(super) fn say(&self, out: &mut dyn std::io::Write) {
        let mut notes = self.branch_notes();
        if self.refuses() {
            notes.drain(..notes.len().min(1));
            if !self.told.get() {
                notes.splice(0..0, self.refusal().map(|why| format!("box: {why}")));
            }
        }
        for note in notes {
            let _ = writeln!(out, "{note}");
        }
    }
}

const SPENT: &str = " is spent: ";
const UNKNOWN: &str = "the target branch is unknown";

/// Whether `why`, the reason of a commit that did not happen, is a refusal of the guard.
pub(super) fn is_refusal(why: &str) -> bool {
    why.contains(SPENT) || why.contains(UNKNOWN)
}

impl Redo {
    /// The box (where it is after the moves `moved`) and the verb of this change, for the message of
    /// the commit that takes it.
    fn named(&self, moved: &[MoveRecord]) -> (String, String) {
        match self {
            Redo::Line { key, words } => (
                key_there(key, moved),
                words.first().cloned().unwrap_or_default(),
            ),
            Redo::Same { key, verb, .. } => (key_there(key, moved), verb.clone()),
        }
    }

    /// The line of the remedy: the command, or a comment when its text is not on it or the box of the
    /// entry on the target is not `known`.
    fn line(&self, moved: &[MoveRecord], known: bool) -> String {
        match self {
            Redo::Line { key, words } if known => {
                // The box a `--to` names may have moved on the target too.
                let mut after_to = false;
                let words: Vec<String> = words
                    .iter()
                    .map(|w| {
                        let word = match (after_to, w.strip_prefix("--to=")) {
                            (true, _) => key_there(w, moved),
                            (false, Some(to)) => format!("--to={}", key_there(to, moved)),
                            (false, None) => w.clone(),
                        };
                        after_to = w == "--to";
                        quoted(&word)
                    })
                    .collect();
                let key = quoted(&key_there(key, moved));
                format!("codescout box {key} {}", words.join(" "))
            }
            Redo::Line { words, .. } => {
                let words: Vec<String> = words.iter().map(|w| quoted(w)).collect();
                format!("# then, in that box: {}", words.join(" "))
            }
            Redo::Same { key, verb, entry } => {
                let of = match known {
                    true => format!(" of box {}", key_there(key, moved)),
                    false => String::new(),
                };
                format!("# then run the same `{verb}` on {entry}{of} again, with the same text")
            }
        }
    }
}

/// Where the remedy takes a write.
enum There {
    /// The project folder of another checkout, which is on the target.
    Checkout(PathBuf),
    /// The project folder `dir` of a linked worktree on the target that the remedy adds at `tmp`,
    /// commits in and removes again: no checkout leaves its branch. `left` when a remedy that
    /// stopped left it there.
    Temporary {
        dir: PathBuf,
        tmp: PathBuf,
        left: bool,
    },
    /// No checkout of the repository has a working tree for it.
    Nowhere,
}

/// Where a write goes to reach the branch `local` from the project at `root`: the checkout that has
/// it, else a temporary worktree on it. The main checkout is shared, so no remedy switches it.
fn there(git: &Git, root: &Path, local: &str) -> There {
    let said = |args: &[&str]| {
        let out = git.run(args, None).ok().filter(|o| o.status.success())?;
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let top = said(&["rev-parse", "--show-toplevel"]).unwrap_or_default();
    let top = Path::new(top.trim_end_matches('\n'));
    let below = git.prefix().unwrap_or_default();
    let listed = said(&["worktree", "list", "--porcelain", "-z"]).unwrap_or_default();
    // One block a checkout, the main one first; a bare repository has no working tree.
    let checkouts: Vec<(PathBuf, String)> = listed
        .split("\0\0")
        .filter(|block| !block.split('\0').any(|l| l == "bare"))
        .filter_map(|block| {
            let mut lines = block.split('\0');
            let dir = PathBuf::from(lines.next()?.strip_prefix("worktree ")?);
            let on = lines
                .find_map(|l| l.strip_prefix("branch refs/heads/"))
                .unwrap_or("no branch");
            dir.is_dir().then(|| (dir, on.to_string()))
        })
        .collect();
    let project = |dir: &Path| match below.as_str() {
        "" => dir.to_path_buf(),
        below => dir.join(below.trim_end_matches('/')),
    };
    // Below the git folder no checkout's status shows it; a relative answer is read from `root`.
    let places = said(&["rev-parse", "--git-common-dir"]).map(|common| {
        let common = root.join(common.trim_end_matches('\n'));
        std::fs::canonicalize(&common)
            .unwrap_or(common)
            .join("box-remedy")
    });
    let other = |dir: &Path| std::fs::canonicalize(dir).ok() != std::fs::canonicalize(top).ok();
    if let Some((dir, _)) = checkouts.iter().find(|(d, on)| on == local && other(d)) {
        // A worktree of a remedy that stopped is taken over, so a line still removes it.
        let real = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.clone());
        return match places.as_ref().filter(|p| real.starts_with(p)) {
            Some(_) => There::Temporary {
                dir: project(&real),
                tmp: real,
                left: true,
            },
            None => There::Checkout(project(dir)),
        };
    }
    let main = !is_linked_worktree(top) || checkouts.iter().any(|(d, _)| !is_linked_worktree(d));
    let (true, Some(places)) = (main, places) else {
        return There::Nowhere;
    };
    let name: String = local
        .chars()
        .map(|c| match c.is_ascii_alphanumeric() || "-_.".contains(c) {
            true => c,
            false => '-',
        })
        .collect();
    // A place git still lists is not free either: `worktree add` refuses it.
    let listed: Vec<&Path> = listed
        .split('\0')
        .filter_map(|l| l.strip_prefix("worktree ").map(Path::new))
        .collect();
    let free = (1..100)
        .map(|n| match n {
            1 => places.join(&name),
            n => places.join(format!("{name}-{n}")),
        })
        .find(|tmp| !tmp.exists() && !listed.contains(&tmp.as_path()));
    match free {
        Some(tmp) => There::Temporary {
            dir: project(&tmp),
            tmp,
            left: false,
        },
        None => There::Nowhere,
    }
}

/// The tracked files of the project at `root` that differ from `HEAD`, staged or not.
fn changed_files(root: &Path) -> Result<BTreeSet<String>> {
    let git = Git::new(root);
    let below = git.prefix()?;
    let args = [
        "status",
        "--porcelain",
        "-z",
        "--untracked-files=no",
        "--no-renames",
    ];
    let out = stdout_of("status", git.run(&args, None)?)?;
    Ok(String::from_utf8_lossy(&out)
        .split('\0')
        .filter_map(|line| line.get(3..)?.strip_prefix(&below).map(str::to_string))
        .collect())
}

/// Whether the revision `rev` holds the path `rel` of the project; a git that cannot say reads as no.
fn is_in(git: &Git, rev: &str, rel: &str) -> bool {
    git.succeeds(&["cat-file", "-e", &format!("{rev}:./{rel}")], None)
        .unwrap_or(false)
}

/// The moves of `target` that this checkout has not made; none when a map cannot be read (a note says
/// that, [`layout_note`]).
fn moves_ahead(root: &Path, target: &str) -> Vec<MoveRecord> {
    let (Ok(theirs), Ok(ours)) = (moves::moves_at(root, target), moves::read_map(root)) else {
        return Vec::new();
    };
    theirs
        .into_iter()
        .filter(|t| !ours.iter().any(|o| o.id == t.id))
        .collect()
}

/// Where the path `rel` stands after the moves `moved`.
fn path_there(rel: &str, moved: &[MoveRecord]) -> String {
    moved.iter().fold(rel.to_string(), |rel, m| {
        match rel.strip_prefix(&format!("{BOXES_DIR}/{}/", m.from)) {
            Some(rest) => format!("{BOXES_DIR}/{}/{rest}", m.to),
            None => rel,
        }
    })
}

/// What names the box `key` after the moves `moved`; a key is an address, or one name of it.
fn key_there(key: &str, moved: &[MoveRecord]) -> String {
    moved.iter().fold(key.to_string(), |key, m| {
        let named = key == m.from || m.from.rsplit('/').next() == Some(&key);
        match named || m.from.split('/').next() == Some(&key) {
            true => m.to.clone(),
            false => key,
        }
    })
}

/// The collection and the entry that the first of `rels` files, for the commit message.
fn filed_as(rels: &[String]) -> (String, String) {
    let first = rels.first().map(String::as_str).unwrap_or_default();
    let folder = first.rsplit_once('/').map_or("", |(folder, _)| folder);
    let key = folder
        .strip_prefix(&format!("{BOXES_DIR}/"))
        .unwrap_or(folder);
    let key = if key.is_empty() { "box" } else { key };
    (key.to_string(), stem(first))
}

/// The name of the file `rel` with no `.md`: the key of an entry.
pub(super) fn stem(rel: &str) -> String {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.strip_suffix(".md").unwrap_or(name).to_string()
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
    let range = format!("{base}..HEAD");
    // A twin pairs with one commit of ours at most ([`paired`]), so a target with fewer code commits
    // than this branch leaves one of ours without a twin: not spent. Two counts decide it without a
    // patch, where the patches of a long branch take minutes.
    if code_commits(&git, &format!("{base}..{target}"))? < code_commits(&git, &range)? {
        return Ok(0);
    }
    let mut names = vec!["log", "--no-merges", "--full-history", "--format="];
    names.extend(["--name-only", "-z"]);
    names.extend(PLAIN_DIFF);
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

/// The non-merge commits of `range` that change a code file ([`CODE`]): the commits [`changes`]
/// reads for that range, counted without a patch.
fn code_commits(git: &Git, range: &str) -> Result<usize> {
    let mut args = vec!["rev-list", "--count", "--no-merges", "--full-history"];
    args.extend([range, "--"]);
    args.extend(CODE);
    let out = stdout_of("rev-list", git.run(&args, None)?)?;
    String::from_utf8_lossy(&out)
        .trim()
        .parse()
        .context("git rev-list --count gives no number")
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
        BranchGuard::new(root).refusal()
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

    // mutation: the count that skips the patches takes a target with as many code commits as the
    // branch for one with fewer, or counts the box commits of the branch.
    #[test]
    fn a_branch_whose_one_code_commit_is_the_targets_one_code_commit_is_spent() {
        let f = repo_after(branch_off);
        let root = f.t.repo.path();
        commit_file(root, "code.txt", &lines(&[(5, "fix")]));
        commit_file(root, "docs/boxes/l/l/new.md", "x\n");
        git_at(root, &["checkout", "-q", "dev"]);
        // Not a cherry-pick: in the same second it makes the same commit, and the branch is merged.
        commit_file(root, "code.txt", &lines(&[(5, "fix")]));
        git_at(root, &["checkout", "-q", "work"]);
        let why = refusal_at(root).unwrap();
        assert!(
            why.starts_with("work is spent: its 1 code commit(s) are all on dev; "),
            "{why}"
        );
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
        for branch in ["work", "dev"] {
            git_at(top, &["checkout", "-q", branch]);
            commit_file(top, "sub/in.txt", "in\n");
        }
        git_at(top, &["checkout", "-q", "work"]);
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
        for branch in ["work", "dev"] {
            git_at(root, &["checkout", "-q", branch]);
            commit_file(root, "code.txt", &lines(&[(1, branch)]));
        }
        git_at(root, &["checkout", "-q", "work"]);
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
        for branch in ["work", "dev"] {
            git_at(root, &["checkout", "-q", branch]);
            commit_file(root, "x.rs", base);
        }
        git_at(root, &["checkout", "-q", "work"]);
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
            // The target gets its copy after the branch, also when a second passes between them.
            commit_file(root, name, "same\n");
            git_at(root, &["checkout", "-q", "dev"]);
            commit_file(root, name, "same\n");
            git_at(root, &["checkout", "-q", "work"]);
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

    /// A guard of a checkout with no target branch.
    pub(in crate::cli::boxes) fn no_guard() -> BranchGuard<'static> {
        BranchGuard::new(Path::new("/"))
    }

    const NEW: &str = "docs/boxes/l/l/2026-12-01-new.md";
    const OLD: &str = "docs/boxes/l/l/2026-11-05-old.md";

    /// What the guard of the checkout `root` says of the new entry [`NEW`].
    fn remedy_of_new(root: &Path) -> String {
        let guard = BranchGuard::new(root);
        guard.before_write();
        guard.wrote(&[NEW]);
        guard.refusal().unwrap()
    }

    // mutation: a checkout that has the target is passed over for a temporary worktree, or the
    // linked worktree gets a switch to a target that is checked out elsewhere.
    #[test]
    fn the_remedy_moves_the_file_to_the_checkout_that_has_the_target() {
        let f = repo_after(spend);
        let main = std::fs::canonicalize(f.t.repo.path()).unwrap();
        let dir = linked(&main);
        let why = remedy_of_new(&dir.path().join("w"));
        let (main, lines) = (main.display().to_string(), why.lines().collect::<Vec<_>>());
        assert!(!why.contains(" switch "), "{why}");
        assert!(
            !why.contains(" worktree "),
            "the checkout on the target serves: {why}"
        );
        assert!(
            lines[0].ends_with(&format!("left in the working tree: {NEW}")),
            "{why}"
        );
        assert!(lines[1].contains("mv -n -- "), "{why}");
        assert!(lines[1].contains(&format!("{main}/{NEW}")), "{why}");
        assert!(
            lines[1].contains(&format!("git -C {main} commit ")),
            "{why}"
        );
    }

    /// The temporary worktree the remedy `why` adds: the word after `worktree add`, which the
    /// branch `dev` follows.
    fn temporary_of(why: &str) -> String {
        let add = why
            .lines()
            .find_map(|l| l.split_once(" worktree add ").map(|(_, rest)| rest))
            .unwrap_or_else(|| panic!("no worktree add: {why}"));
        let tmp = add.strip_suffix(" dev").unwrap_or_else(|| panic!("{why}"));
        tmp.to_string()
    }

    // mutation: the main checkout is switched to the target, or the commit runs in it; the
    // temporary worktree is added at a place that exists or that shows in a checkout's status, is
    // not removed, or is removed with `--force`.
    #[test]
    fn the_remedy_in_the_main_checkout_commits_through_a_temporary_worktree() {
        let f = repo_after(spend);
        let root = std::fs::canonicalize(f.t.repo.path()).unwrap();
        std::fs::create_dir_all(root.join("sub")).unwrap();
        for (at, below) in [(root.clone(), ""), (root.join("sub"), "/sub")] {
            let why = remedy_of_new(&at);
            assert!(!why.contains(" switch "), "{why}");
            let tmp = temporary_of(&why);
            assert!(!Path::new(&tmp).exists(), "{why}");
            assert!(
                tmp.starts_with(&format!("{}/.git/", root.display())),
                "below the git folder, which no status shows: {why}"
            );
            let lines: Vec<&str> = why.lines().skip(1).collect();
            assert_eq!(lines.len(), 4, "{why}");
            let at_s = at.display();
            assert_eq!(lines[0], format!("git -C {at_s} worktree add {tmp} dev"));
            assert!(lines[1].starts_with("# if a line fails, "), "{why}");
            assert!(
                lines[2].starts_with(&format!(
                    "mkdir -p -- {tmp}{below}/docs/boxes/l/l && mv -n -- {at_s}/{NEW} {tmp}{below}/{NEW} && "
                )),
                "{why}"
            );
            assert!(
                lines[2].contains(&format!(
                    " && git -C {tmp}{below} commit -m 'docs(trackers): l/l: add 2026-12-01-new' "
                )),
                "{why}"
            );
            assert!(lines[2].ends_with(" || exit 1"), "{why}");
            assert_eq!(lines[3], format!("git -C {at_s} worktree remove {tmp}"));
        }
    }

    /// Give the repository at `root` the identity and settings a commit that the shell runs needs.
    fn identity(root: &Path) {
        for (key, value) in [
            ("user.name", "t"),
            ("user.email", "t@example.com"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", "/dev/null"),
        ] {
            git_at(root, &["config", key, value]);
        }
    }

    /// Run the remedy of the refusal `why` with `sh -e` at `at`: whether it ran to the end, and what
    /// it said.
    fn follow(at: &Path, why: &str) -> (bool, String) {
        let script: Vec<&str> = why.lines().skip(1).collect();
        let out = std::process::Command::new("sh")
            .args(["-e", "-c", &script.join("\n")])
            .current_dir(at)
            .output()
            .unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.success(), said)
    }

    // mutation: a line of the remedy fails under `sh -e`; the commit lands on the branch of a
    // checkout, or not on the target; the temporary worktree stays, or the write stays here.
    #[test]
    fn the_printed_remedy_runs_and_leaves_every_checkout_on_its_branch() {
        for linked_here in [false, true] {
            let f = repo_after(spend);
            let main = std::fs::canonicalize(f.t.repo.path()).unwrap();
            identity(&main);
            let mut keep = None;
            let here = match linked_here {
                false => main.clone(),
                true => {
                    let dir = linked(&main);
                    git_at(&main, &["checkout", "-q", "-b", "other"]);
                    let w = dir.path().join("w");
                    keep = Some(dir);
                    w
                }
            };
            let state = || {
                (
                    git_at(&main, &["branch", "--show-current"]),
                    git_at(&main, &["rev-parse", "HEAD"]),
                    git_at(&main, &["worktree", "list", "--porcelain"]),
                )
            };
            let before = state();
            let dev = git_at(&main, &["rev-parse", "dev"]);
            std::fs::create_dir_all(here.join(NEW).parent().unwrap()).unwrap();
            std::fs::write(here.join(NEW), "the entry\n").unwrap();
            let why = remedy_of_new(&here);
            let tmp = temporary_of(&why);
            let (ok, said) = follow(&here, &why);
            assert!(ok, "linked={linked_here}: {why}\n{said}");
            assert_eq!(state(), before, "{why}\n{said}");
            assert_eq!(git_at(&main, &["rev-parse", "dev~1"]), dev, "{why}");
            assert_eq!(
                git_at(&main, &["show", &format!("dev:{NEW}")]),
                "the entry",
                "{why}"
            );
            assert!(!Path::new(&tmp).exists(), "{why}");
            assert!(!here.join(NEW).exists(), "{why}");
            assert_eq!(git_at(&here, &["status", "--porcelain"]), "", "{why}");
            drop(keep);
        }
    }

    // mutation: the free place of the temporary worktree is read from the folder of the main
    // checkout, which is on another branch, or from the temporary worktree, which does not exist yet.
    #[test]
    fn the_free_place_of_the_temporary_worktree_is_read_from_the_target() {
        let f = repo_after(spend);
        let main = std::fs::canonicalize(f.t.repo.path()).unwrap();
        let dir = linked(&main);
        let w = dir.path().join("w");
        git_at(&main, &["checkout", "-q", "-b", "other"]);
        std::fs::create_dir_all(main.join(NEW).parent().unwrap()).unwrap();
        std::fs::write(main.join(NEW), "only in the main checkout\n").unwrap();
        let why = remedy_of_new(&w);
        assert!(
            why.contains(&format!("mv -n -- {}/{NEW} ", w.display())),
            "{why}"
        );
        assert!(!why.contains("already"), "{why}");
        std::fs::remove_file(main.join(NEW)).unwrap();
        git_at(&main, &["checkout", "-q", "dev"]);
        commit_file(&main, NEW, "on dev\n");
        git_at(&main, &["checkout", "-q", "other"]);
        let why = remedy_of_new(&w);
        assert!(
            why.contains(&format!("# {NEW} is on dev already: carry the text")),
            "{why}"
        );
        assert!(!why.contains("mv -n"), "{why}");
    }

    // mutation: a file git ignores is moved into the temporary worktree, whose remove deletes it
    // with no word.
    #[test]
    fn a_file_git_ignores_never_goes_into_the_temporary_worktree() {
        const HIDDEN: &str = "docs/boxes/l/l/.hidden/2026-12-01-new/trace.log";
        let f = repo_after(spend);
        let root = std::fs::canonicalize(f.t.repo.path()).unwrap();
        let guard = BranchGuard::new(&root);
        guard.before_write();
        guard.wrote(&[NEW]);
        guard.hides(HIDDEN);
        let why = guard.refusal().unwrap();
        assert!(
            !why.contains(&format!("{}/{HIDDEN}", root.display())),
            "{why}"
        );
        assert!(
            why.contains(&format!(
                "# git ignores {HIDDEN}, so it stays in this checkout"
            )),
            "{why}"
        );
        let tmp = temporary_of(&why);
        assert!(
            why.contains(&format!(
                "\ngit -C {} worktree remove {tmp}",
                root.display()
            )),
            "{why}"
        );
    }

    // mutation: a file git ignores that a whole write moved goes back into the temporary worktree,
    // whose remove deletes it with no word.
    #[test]
    fn a_moved_file_git_ignores_goes_back_into_this_checkout() {
        const MOVED: &str = "docs/boxes/m/m/.hidden/2026-12-01-new/trace.log";
        const HIDDEN: &str = "docs/boxes/l/l/.hidden/2026-11-05-old/trace.log";
        let f = repo_after(|root| {
            commit_file(root, OLD, "old\n");
            spend(root);
        });
        let root = std::fs::canonicalize(f.t.repo.path()).unwrap();
        let guard = BranchGuard::new(&root);
        guard.before_write();
        guard.hides(MOVED);
        let redo = Redo::Line {
            key: "l".into(),
            words: vec!["promote".into(), "2026-11-05-old".into()],
        };
        guard.instead(OLD, redo, vec![(MOVED.into(), HIDDEN.into())]);
        let why = guard.refusal().unwrap();
        let tmp = temporary_of(&why);
        let root_s = root.display();
        assert!(
            why.contains(&format!("mv -n -- {root_s}/{MOVED} {root_s}/{HIDDEN}")),
            "{why}"
        );
        assert!(!why.contains(&format!("{tmp}/")), "{why}");
        assert!(
            why.contains(&format!(
                "# git ignores {HIDDEN}, so it stays in this checkout"
            )),
            "{why}"
        );
    }

    // mutation: a step that fails inside the chain lets `sh -e` go on to the remove, because the
    // chain is not the last line; or the worktree a stopped remedy left is taken for a checkout on
    // the target, so no line ever removes it.
    #[test]
    fn a_remedy_that_stops_leaves_its_worktree_to_the_next_remedy() {
        let f = repo_after(spend);
        let root = std::fs::canonicalize(f.t.repo.path()).unwrap();
        identity(&root);
        let listed = git_at(&root, &["worktree", "list", "--porcelain"]);
        // The entry file is not there, so its `mv` fails.
        let why = remedy_of_new(&root);
        let tmp = temporary_of(&why);
        let remove = format!("git -C {} worktree remove {tmp}", root.display());
        assert_eq!(
            why.lines().nth(2).unwrap(),
            format!("# if a line fails, what moved is in {tmp}: commit it there, then {remove} (never --force)"),
            "{why}"
        );
        let (ok, said) = follow(&root, &why);
        assert!(!ok, "the failed step stops the run: {why}\n{said}");
        assert!(Path::new(&tmp).is_dir(), "{why}\n{said}");
        std::fs::create_dir_all(root.join(NEW).parent().unwrap()).unwrap();
        std::fs::write(root.join(NEW), "the entry\n").unwrap();
        let why = remedy_of_new(&root);
        assert!(!why.contains(" worktree add "), "{why}");
        assert_eq!(
            why.lines().nth(1).unwrap(),
            format!("# {tmp} is left on dev by a remedy that stopped: commit what it holds there, then {remove} (never --force)"),
            "{why}"
        );
        assert_eq!(why.lines().last().unwrap(), remove, "{why}");
        let (ok, said) = follow(&root, &why);
        assert!(ok, "{why}\n{said}");
        assert!(!Path::new(&tmp).exists(), "{why}");
        assert_eq!(git_at(&root, &["worktree", "list", "--porcelain"]), listed);
        assert_eq!(git_at(&root, &["show", &format!("dev:{NEW}")]), "the entry");
    }

    // mutation: the commit after the re-run is named by the second word of the verb, which can be a
    // flag or missing, or by the first entry alone.
    #[test]
    fn the_commit_after_the_re_run_names_every_restored_entry() {
        const OLD2: &str = "docs/boxes/l/l/2026-11-06-older.md";
        let f = repo_after(|root| {
            commit_file(root, OLD, "old\n");
            commit_file(root, OLD2, "older\n");
            spend(root);
        });
        let root = f.t.repo.path();
        let guard = BranchGuard::new(root);
        guard.before_write();
        for (rel, words) in [
            (OLD, vec!["edit", "--title", "x", "2026-11-05-old"]),
            (OLD2, vec!["end"]),
        ] {
            std::fs::write(root.join(rel), "changed\n").unwrap();
            let words = words.into_iter().map(str::to_string).collect();
            guard.again(
                rel,
                Redo::Line {
                    key: "l".into(),
                    words,
                },
            );
        }
        let why = guard
            .commit_line("l", "edit", "x", &[OLD, OLD2])
            .unwrap_err();
        assert!(
            why.contains(
                " commit -m 'docs(trackers): l: edit 2026-11-05-old 2026-11-06-older'; }\n"
            ),
            "{why}"
        );
    }

    // mutation: a `/` of the branch name stays in the folder name, or a place git still lists but
    // that is gone from the disk is taken for free, where `worktree add` refuses it.
    #[test]
    fn the_temporary_worktree_takes_a_free_place_named_after_the_branch() {
        let f = repo_after(spend);
        let root = std::fs::canonicalize(f.t.repo.path()).unwrap();
        git_at(&root, &["branch", "feature/x", "dev"]);
        f.t.write(roles::ROLES_FILE, "[branch]\ntarget = \"feature/x\"\n");
        let places = root.join(".git/box-remedy");
        let add = |name: &str| format!(" worktree add {}/{name} feature/x\n", places.display());
        let why = remedy_of_new(&root);
        assert!(why.contains(&add("feature-x")), "{why}");
        let gone = places.join("feature-x");
        git_at(
            &root,
            &["worktree", "add", "-q", "--detach", gone.to_str().unwrap()],
        );
        std::fs::remove_dir_all(&gone).unwrap();
        let why = remedy_of_new(&root);
        assert!(why.contains(&add("feature-x-2")), "{why}");
    }

    // mutation: the remedy of a project below the root of a linked worktree moves to the root of the
    // main checkout, or `is_linked_worktree` is asked of the project folder and says no.
    #[test]
    fn the_remedy_keeps_the_project_folder_below_the_root() {
        let f = repo_after(spend);
        let main = std::fs::canonicalize(f.t.repo.path()).unwrap();
        commit_file(&main, "sub/keep.txt", "x\n");
        // The branch is spent again: the code commit has its twin on the target.
        git_at(&main, &["checkout", "-q", "dev"]);
        commit_file(&main, "sub/keep.txt", "x\n");
        git_at(&main, &["checkout", "-q", "work"]);
        let dir = linked(&main);
        let why = remedy_of_new(&dir.path().join("w/sub"));
        assert!(
            why.contains(&format!("{}/sub/{NEW}", main.display())),
            "{why}"
        );
        assert!(!why.contains(" switch "), "{why}");
        assert!(!why.contains(" worktree add "), "{why}");
    }

    // mutation: with the main checkout on another branch and no checkout on the target, the remedy
    // switches the main checkout, or takes the write into its folder, or leaves the project folder
    // below the root out of the temporary worktree.
    #[test]
    fn the_remedy_in_a_linked_worktree_names_no_main_checkout_off_the_target() {
        let f = repo_after(spend);
        let main = std::fs::canonicalize(f.t.repo.path()).unwrap();
        commit_file(&main, "sub/keep.txt", "x\n");
        git_at(&main, &["checkout", "-q", "dev"]);
        commit_file(&main, "sub/keep.txt", "x\n");
        git_at(&main, &["checkout", "-q", "work"]);
        let dir = linked(&main);
        git_at(&main, &["checkout", "-q", "-b", "other"]);
        let here = dir.path().join("w/sub");
        let why = remedy_of_new(&here);
        assert!(!why.contains(" switch "), "{why}");
        let main_s = main.display().to_string();
        let tmp = temporary_of(&why);
        assert!(tmp.starts_with(&format!("{main_s}/.git/")), "{why}");
        // The main checkout appears only as the git folder that holds the temporary worktree.
        assert_eq!(
            why.matches(&format!("{main_s}/")).count(),
            why.matches(&format!("{main_s}/.git/")).count(),
            "{why}"
        );
        assert!(!why.contains(&format!("git -C {main_s} ")), "{why}");
        let line = why.lines().nth(3).unwrap();
        assert!(line.contains(&format!(" {tmp}/sub/{NEW} ")), "{why}");
        assert!(line.contains(&format!("git -C {tmp}/sub commit ")), "{why}");
        assert_eq!(
            why.matches("# ").count(),
            1,
            "no step left to a comment, the recovery line aside: {why}"
        );
        assert_eq!(
            why.lines().last().unwrap(),
            format!("git -C {} worktree remove {tmp}", here.display())
        );
    }

    // mutation: an edited file is committed on the branch, or carried over the text of the target.
    #[test]
    fn the_remedy_of_an_edit_restores_the_file_and_runs_the_verb_again() {
        let f = repo_after(|root| {
            commit_file(root, OLD, "old\n");
            spend(root);
        });
        let root = f.t.repo.path();
        let guard = BranchGuard::new(root);
        guard.before_write();
        std::fs::write(root.join(OLD), "new\n").unwrap();
        guard.again(
            OLD,
            Redo::Line {
                key: "l".into(),
                words: vec!["close".into(), "2026-11-05-old".into(), "it's done".into()],
            },
        );
        let why = guard
            .commit_line("l", "close", "2026-11-05-old", &[OLD])
            .unwrap_err();
        let lines: Vec<&str> = why.lines().collect();
        assert_eq!(lines.len(), 7, "{why}");
        let tmp = temporary_of(&why);
        assert!(
            lines[1].ends_with(&format!(" worktree add {tmp} dev")),
            "{why}"
        );
        assert!(
            lines[3].ends_with(&format!(" restore -- {OLD} || exit 1")),
            "{why}"
        );
        assert_eq!(
            lines[4],
            format!(r"cd {tmp} && codescout box l close 2026-11-05-old 'it'\''s done'"),
            "{why}"
        );
        // The verb commits no changed entry: the remedy commits it before the worktree goes.
        let there = format!("git -C {tmp}");
        assert_eq!(
            lines[5],
            format!(
                "{there} add -A -- docs/boxes && {{ {there} diff --cached --quiet || {there} \
                 commit -m 'docs(trackers): l: close 2026-11-05-old'; }}"
            ),
            "{why}"
        );
        assert!(
            lines[6].ends_with(&format!(" worktree remove {tmp}")),
            "{why}"
        );
        assert!(!why.contains(" switch "), "{why}");
        // The second call gives the cause alone.
        assert_eq!(guard.refusal().unwrap().lines().count(), 1);
    }

    // mutation: a file nobody looked at before the write is restored.
    #[test]
    fn a_file_whose_state_before_the_write_is_not_known_is_not_restored() {
        let f = repo_after(|root| {
            commit_file(root, OLD, "old\n");
            spend(root);
        });
        let guard = BranchGuard::new(f.t.repo.path());
        guard.wrote(&[OLD]);
        let why = guard.refusal().unwrap();
        assert!(!why.contains(" restore "), "{why}");
        assert!(why.contains("by hand"), "{why}");
        // Nobody asked git, so the text does not claim it did.
        assert!(
            why.contains(&format!("# {OLD} may hold changes from before this write")),
            "{why}"
        );
        assert!(!why.contains("held uncommitted"), "{why}");
    }

    // mutation: the verb is run again for an entry that is carried by hand, so its change lands
    // twice, or the run stops before the entries after it.
    #[test]
    fn an_entry_carried_by_hand_is_not_run_again() {
        const OLD2: &str = "docs/boxes/l/l/2026-11-06-older.md";
        let f = repo_after(|root| {
            commit_file(root, OLD, "old\n");
            commit_file(root, OLD2, "older\n");
            spend(root);
        });
        let root = f.t.repo.path();
        std::fs::write(root.join(OLD), "changed before\n").unwrap();
        let guard = BranchGuard::new(root);
        guard.before_write();
        for rel in [OLD, OLD2] {
            std::fs::write(root.join(rel), "superseded\n").unwrap();
            let entry = stem(rel);
            guard.again(
                rel,
                Redo::Line {
                    key: "l".into(),
                    words: vec!["close".into(), entry],
                },
            );
        }
        let why = guard
            .commit_line("l", "supersede", "new", &[OLD, OLD2])
            .unwrap_err();
        assert!(
            why.contains(&format!(
                "# {OLD} held uncommitted changes before this write"
            )),
            "{why}"
        );
        assert!(
            why.contains(&format!(" restore -- {OLD2} || exit 1\n")),
            "{why}"
        );
        // A step by hand happens in the temporary worktree, so the remedy leaves it there.
        let tmp = temporary_of(&why);
        let last = why.lines().last().unwrap();
        assert!(
            last.starts_with(&format!("# do the steps by hand in {tmp}")),
            "{why}"
        );
        assert!(last.ends_with(&format!(" worktree remove {tmp}")), "{why}");
        assert!(
            why.contains("codescout box l close 2026-11-06-older"),
            "{why}"
        );
        assert!(
            !why.contains("close 2026-11-05-old\n") && !why.ends_with("close 2026-11-05-old"),
            "{why}"
        );
        assert_eq!(why.matches("codescout box ").count(), 1, "{why}");
    }

    // mutation: a target that cannot be told is read as "no target", so there is no guard, or the
    // remedy names a target nobody knows.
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
        let why = remedy_of_new(root);
        assert!(
            why.ends_with(&format!(
                "left in the working tree: {NEW}; repair that file, then commit what is left"
            )),
            "{why}"
        );
        assert_eq!(why.lines().count(), 1, "{why}");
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

    // The last commit's subject stands before the advice in a stuck reason, and it is free text.
    // mutation: cut the reason at the first `, then commit `.
    #[test]
    fn a_commit_subject_with_the_words_of_the_advice_does_not_cut_a_stuck_reason() {
        let f = repo_after(spend);
        let what =
            "HEAD holds a version of d/a.md this chain did not start from; the last commit of \
                    d/a.md is abc1234 2026-12-10 docs: read it, then commit it; read `git diff -- \
                    d/a.md`";
        let mut stuck = vec![(
            "d/a.md".to_string(),
            format!("{what}, then commit the path by hand to settle it: git add -- d/a.md"),
        )];
        BranchGuard::new(f.t.repo.path()).settle_stuck(&mut stuck);
        let why = &stuck[0].1;
        assert!(
            why.starts_with(&format!("{what}; work is spent: ")),
            "{why}"
        );
        assert!(!why.contains("git add"), "{why}");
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
        assert!(guard.refusal().is_some());
        let mut out = Vec::new();
        guard.say(&mut out);
        assert_eq!(String::from_utf8(out).unwrap(), "");
    }
}
