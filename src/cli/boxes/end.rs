//! The core verb `codescout box <target> end`: a stream whose work is done ends where it stands.
//! `end` writes the line `ended: <today>` into the frontmatter of the stream's readme and moves no
//! file, so every path, every entry key and every catalog row stays as it was. An ended stream is
//! left out of the root view and has no hot view; `list --all` still lists its entries.
//!
//! A stream ends when no entry is open and no file of it fails to be judged: an entry that is not
//! terminal (a status the readme does not declare counts as not terminal), an entry file that does
//! not parse, a file that cannot be read and a second readme each refuse it, and the refusal names
//! the file. An empty stream ends. A ledger has no end, a stream that has ended already is said so,
//! a box of several collections needs the collection named (`codescout box <box>/<collection>
//! end`), and a linked worktree is refused where the write gate is closed
//! ([`worktree_write_refusal`]); on a checkout whose gate is open the worktree's own readme is
//! written.
//!
//! A `fixed` or `mitigated` bug entry that declares no fix pair refuses too: an ended stream is
//! out of the doctor sweep that asks for the pair (`refuse_unanchored_archive`), so `end` asks the
//! same question of each live entry.
//!
//! The line is spliced into the readme's frontmatter after the `exit_when` entry, byte for byte
//! ([`with_ended`]: the frontmatter is never parsed and written again), and the file is written
//! through the catalogued write ([`write_catalogued_file`]), under the project write lock. Nothing
//! is committed: the answer is the readme's path with the day, then the one line that commits it.
//!
//! The collection keeps two more folders beside its entries: the copy of its verbs
//! (`.codescout/box/scripts/<box>/<collection>`) and the state of their runs
//! (`.codescout/box/state/<box>/<collection>`). The end removes both ([`release_folders`]): the
//! verb copy when git holds it with no change below it, the state folder always. A verb copy that
//! git does not hold, or that has changes, stays. The answer names what went on a `released:` line
//! and what stayed on a `left:` line, and the commit line carries each tracked folder it removed.
//!
//! [`write_catalogued_file`]: crate::librarian::util::write_catalogued_file

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Result;
use chrono::NaiveDate;
use serde_json::json;

use super::names::{is_root_ledger, scripts_dir, state_dir};
use super::record::commit_line;
use super::write::{context_of, project_flag, refused, worktree_write_refusal, Refusal};
use crate::cli::hot_view::Outcome;
use crate::librarian::identity::key::is_folder_index;
use crate::librarian::lifecycle::address::Address;
use crate::librarian::lifecycle::collection::{
    load_collection_lenient, CollectionLoadError, LoadedCollection,
};
use crate::librarian::lifecycle::entry::class_of;
use crate::librarian::lifecycle::schema::{Lifetime, StatusClass, KEY_ENDED};
use crate::librarian::lifecycle::tree::TreeProblem;
use crate::librarian::tools::doctor::refuse_unanchored_archive;
use crate::librarian::tools::LibrarianRecoverableError;

/// How many names a refusal lists before it counts the rest.
const NAMED: usize = 3;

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
    /// Live `fixed` or `mitigated` bug entries with no fix pair, which an ended stream would keep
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
/// could not be read and a second readme (none of them an entry of the stream) are `unjudged`:
/// nothing says they are terminal.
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
    // The door's guard for an entry that leaves the doctor sweep: a live entry only (an archived
    // one was outside the check). The kind is the catalog's, `entry`.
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
    /// At least one entry, all terminal, and every file judged.
    pub(super) can_end: bool,
    /// Entries that are not terminal.
    pub(super) open: usize,
    /// The readme's `stale_after`, in days.
    pub(super) stale_after: Option<u32>,
}

/// The view of the live stream `loaded` for the root report; `None` for a ledger or a stream that
/// has ended.
pub(super) fn stream_view(root: &Path, loaded: &LoadedCollection) -> Option<StreamView> {
    if loaded.schema().lifetime != Lifetime::Stream || loaded.node().ended {
        return None;
    }
    let ready = readiness(root, loaded);
    Some(StreamView {
        can_end: ready.entries > 0
            && ready.open.is_empty()
            && ready.unjudged.is_empty()
            && ready.unanchored.is_empty(),
        open: ready.open.len(),
        stale_after: loaded.node().schema.stale_after_days,
    })
}

/// The days since the last commit that touched the folder `dir` (repo-relative), as of `today`;
/// `None` when git cannot say or no commit touched the folder.
pub(super) fn quiet_days(root: &Path, today: NaiveDate, dir: &str) -> Option<i64> {
    let day = super::open::git(root, &["log", "-1", "--format=%cs", "--", dir])?;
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
            hint: Some("usage: codescout box <box>/<collection> end".to_string()),
        }),
    }
}

/// `codescout box <target> end` in the checkout `root`: refuse a linked worktree where the write
/// cannot run there ([`worktree_write_refusal`]) and an argument, take the project write lock and
/// end the stream as of today ([`end_in`]).
pub async fn end(root: &Path, key: &str, args: &[String], json: bool) -> Result<Outcome> {
    if let Some(r) = worktree_write_refusal(root, key, "end") {
        return Ok(refused(json, &r));
    }
    if let Err(r) = parse(args) {
        return Ok(refused(json, &r));
    }
    let ctx = context_of(root).await?;
    let _lock = crate::cli::write_lock::take(&ctx, &format!("box {key} end")).await?;
    let roots = crate::librarian::tools::managed_roots(&ctx);
    let today = chrono::Utc::now().date_naive();
    Ok(end_in(root, key, today, json, &roots))
}

/// Write `ended: <today>` into the readme of the stream `key` when nothing stands in the way
/// ([`ended`] says what the checks are), and answer with the readme and its commit line. `roots`
/// are the managed roots the catalogued write judges the path by.
fn end_in(root: &Path, key: &str, today: NaiveDate, json: bool, roots: &[PathBuf]) -> Outcome {
    match ended(root, key, today, roots) {
        Ok(done) => answer(json, key, today, &done),
        Err(r) => refused(json, &r),
    }
}

/// What a finished end wrote.
struct Ended {
    /// The collection's address.
    address: String,
    /// The readme, repo-relative.
    readme: String,
    /// The folders of the collection, beside its entries, that `end` removed.
    released: Vec<Released>,
    /// The folders of the collection that `end` left: path and why.
    left: Vec<String>,
}

/// A folder of the collection, beside its entries, that `end` removed.
struct Released {
    path: String,
    /// Whether git tracked it, so the removal needs staging.
    tracked: bool,
}

/// The checks and the write: the target is a live stream, no entry is open, every file is judged
/// and no fixed bug lacks its fix pair; then the readme gets `ended: <today>`.
fn ended(root: &Path, key: &str, today: NaiveDate, roots: &[PathBuf]) -> Result<Ended, Refusal> {
    let loaded = match load_collection_lenient(root, key) {
        Ok(loaded) => loaded,
        Err(e @ CollectionLoadError::Ambiguous { .. }) => {
            return Err(Refusal {
                reason: e.to_string(),
                hint: Some("run `codescout box <box>/<collection> end` with the address".into()),
            })
        }
        Err(e) => {
            return Err(Refusal {
                reason: e.to_string(),
                hint: Some(
                    "`codescout box` lists the boxes; run `codescout box <box>/<collection> end` \
                     with the address of a stream"
                        .to_string(),
                ),
            })
        }
    };
    let address = loaded.address.to_string();
    match loaded.schema().lifetime {
        Lifetime::Stream => {}
        Lifetime::Ledger => {
            return Err(Refusal {
                reason: format!("`{address}` is a ledger, and a ledger has no end"),
                hint: Some(
                    "`end` writes `ended:` into the readme of a stream whose work is done".into(),
                ),
            })
        }
    }
    if let Some(day) = loaded.schema().ended {
        return Err(Refusal {
            reason: format!("the stream `{address}` has ended already, on {day}"),
            hint: Some(format!(
                "nothing to write; `codescout box {address} list --all` lists its entries"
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
                "box `{key}` has {} with no fix pair, which an ended stream would keep from the \
                 doctor sweep: {}",
                count(items.len(), "bug entry", "bug entries"),
                named(&items)
            ),
            hint: Some(
                format!(
                    "give each entry a fix pair, or set another status, then run `codescout box \
                     {key} end` again. {remedy}"
                )
                .trim_end()
                .to_string(),
            ),
        });
    }
    let readme = readme_of(root, &loaded.dir).ok_or_else(|| {
        Refusal::new(format!(
            "`{}` has no readme to write `ended:` into; nothing was written",
            loaded.dir
        ))
    })?;
    let abs = root.join(&readme);
    let cannot = |why: String| Refusal {
        reason: format!("cannot write `ended:` into `{readme}`: {why}; nothing was written"),
        hint: Some(format!(
            "fix the cause, then run `codescout box {address} end` again"
        )),
    };
    let text = std::fs::read_to_string(&abs).map_err(|e| cannot(e.to_string()))?;
    let spliced = with_ended(&text, today)
        .ok_or_else(|| cannot("the readme has no frontmatter block".to_string()))?;
    crate::librarian::util::write_catalogued_file(roots, &abs, spliced)
        .map_err(|e| cannot(crate::cli::hot_view::one_line(&e)))?;
    let (released, left) = release_folders(root, &loaded.address);
    Ok(Ended {
        address,
        readme,
        released,
        left,
    })
}

/// The readme of the collection folder `dir` (repo-relative), repo-relative: the first file of the
/// folder, in name order, whose name reads as a readme.
fn readme_of(root: &Path, dir: &str) -> Option<String> {
    let name = std::fs::read_dir(root.join(dir))
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| is_folder_index(n))
        .min()?;
    Some(format!("{dir}/{name}"))
}

/// Release the folders the collection `address` keeps beside its entries: the copy of its verbs
/// (`.codescout/box/scripts/<box>/<collection>`) and the state of their runs
/// (`.codescout/box/state/<box>/<collection>`). An ended stream has no use for either, and a
/// `box missing` line per folder stays in the root view while they remain. One rule keeps this to
/// what can be undone:
///
/// - the verb copy goes when git holds it and shows no change below it, so a checkout restores it;
///   a copy git does not hold, or one with changes, stays and is named in `left`;
/// - the state folder goes whatever git says: its own `.gitignore` keeps it out of the repository,
///   and a verb only caches there.
///
/// The root ledger's verbs are the root verbs, shared by every box: they never go. A folder that
/// cannot be removed stays too, and is named. Nothing here fails the end: the readme is written by
/// now.
fn release_folders(root: &Path, address: &Address) -> (Vec<Released>, Vec<String>) {
    let (mut released, mut left) = (Vec::new(), Vec::new());
    if is_root_ledger(address) {
        return (released, left);
    }
    let rel = |abs: PathBuf| {
        crate::util::fs::to_forward_slash(abs.strip_prefix(root).unwrap_or(&abs))
    };
    for (dir, is_state) in [
        (rel(scripts_dir(root, Some(address))), false),
        (rel(state_dir(root, address)), true),
    ] {
        if !root.join(&dir).is_dir() {
            continue;
        }
        let tracked = super::open::git(root, &["ls-files", "--", &dir]).map(|l| !l.is_empty());
        let changed =
            super::open::git(root, &["status", "--porcelain", "--", &dir]).map(|l| !l.is_empty());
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

/// `text` with the line `ended: <day>` spliced into its frontmatter: after the `exit_when` entry
/// (its key line and the lines that continue it: indented ones, and blank ones an indented line
/// follows), or, with no `exit_when`, before
/// the closing `---`. Every other byte stays, and the new line ends as the opening `---` line does.
/// `None` when `text` does not start with a closed frontmatter block.
pub(super) fn with_ended(text: &str, day: NaiveDate) -> Option<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let opening = lines.first()?;
    if opening.trim_end_matches(['\n', '\r']) != "---" {
        return None;
    }
    let newline = if opening.ends_with("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let close = lines
        .iter()
        .skip(1)
        .position(|l| l.trim_end_matches(['\n', '\r']) == "---")?
        + 1;
    let key_of = |line: &str| -> Option<String> {
        let first = line.chars().next()?;
        if first.is_whitespace() || first == '#' {
            return None;
        }
        line.split_once(':').map(|(k, _)| k.trim().to_string())
    };
    let at = match (1..close).find(|&i| key_of(lines[i]).as_deref() == Some("exit_when")) {
        Some(i) => {
            let mut j = i + 1;
            // The lines that continue the value: indented ones (a folded or block value), and
            // blank lines that an indented line follows (a blank line inside a block value).
            let indented = |l: &str| l.starts_with([' ', '\t']);
            let blank = |l: &str| l.trim_end_matches(['\n', '\r']).is_empty();
            loop {
                if j < close && indented(lines[j]) {
                    j += 1;
                    continue;
                }
                let mut k = j;
                while k < close && blank(lines[k]) {
                    k += 1;
                }
                if k > j && k < close && indented(lines[k]) {
                    j = k;
                    continue;
                }
                break;
            }
            j
        }
        None => close,
    };
    let mut out = String::with_capacity(text.len() + 24);
    for line in &lines[..at] {
        out.push_str(line);
    }
    // A last frontmatter line without its line break gets one before the new line.
    if !out.ends_with('\n') {
        out.push_str(newline);
    }
    out.push_str(&format!("{KEY_ENDED}: {day}{newline}"));
    for line in &lines[at..] {
        out.push_str(line);
    }
    Some(out)
}

/// The answer of an end: the readme with the day it ended, then the one line that commits it with
/// each tracked folder it released, then the `released:` and `left:` lines when the collection had
/// such folders; under `--json` one object with the same.
fn answer(json: bool, key: &str, today: NaiveDate, done: &Ended) -> Outcome {
    let paths: Vec<&str> = std::iter::once(done.readme.as_str())
        .chain(
            done.released
                .iter()
                .filter(|r| r.tracked)
                .map(|r| r.path.as_str()),
        )
        .collect();
    let line = commit_line(&done.address, "ended", &today.to_string(), &paths);
    let released: Vec<&str> = done.released.iter().map(|r| r.path.as_str()).collect();
    let stdout = if json {
        let mut v = json!({
            "done": true, "box": key, "address": done.address, "path": done.readme,
            "ended": today.to_string(),
        });
        match &line {
            Ok(line) => v["commit"] = json!(line),
            Err(why) => v["commit_note"] = json!(why),
        }
        if !released.is_empty() {
            v["released"] = json!(released);
        }
        if !done.left.is_empty() {
            v["left"] = json!(done.left);
        }
        format!("{v}\n")
    } else {
        let commit = line.unwrap_or_else(|why| why);
        let mut text = format!("{}: {KEY_ENDED}: {today}\n{commit}\n", done.readme);
        if !released.is_empty() {
            text.push_str(&format!("released: {}\n", released.join(", ")));
        }
        if !done.left.is_empty() {
            text.push_str(&format!("left: {}\n", done.left.join("; ")));
        }
        text
    };
    Outcome { code: 0, stdout }
}

#[cfg(test)]
mod tests {
    use super::super::open::open_root;
    use super::super::tests::Repo;
    use super::*;
    use crate::librarian::lifecycle::collection::load_collection_dir;
    use serde_json::Value;

    fn readme_text(extra: &str) -> String {
        format!(
            "---\ntitle: S\nlifetime: stream\nentry_kinds: [f]\nstatuses: {{open: open, done: terminal}}\ninitial_status: open\nexit_when: it ships\n{extra}---\nThe readme body.\n"
        )
    }

    /// The folder of the collection `key` of the box `key`.
    fn dir(key: &str) -> String {
        format!("docs/boxes/{key}/{key}")
    }

    fn stream(r: &Repo, key: &str, extra: &str) {
        r.write(&format!("{}/readme.md", dir(key)), &readme_text(extra));
    }

    fn entry(r: &Repo, key: &str, name: &str, status: &str) {
        r.write(
            &format!("{}/{name}.md", dir(key)),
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

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 22).unwrap()
    }

    /// `end` of the stream `key` in `r` on [`today`], with no managed root.
    fn end_of(r: &Repo, key: &str, json: bool) -> Outcome {
        end_in(r.path(), key, today(), json, &[])
    }

    fn readme(r: &Repo, key: &str) -> String {
        std::fs::read_to_string(r.path().join(dir(key)).join("readme.md")).unwrap()
    }

    /// Whether the readme of `key` carries an `ended:` line.
    fn has_ended(r: &Repo, key: &str) -> bool {
        readme(r, key).lines().any(|l| l.starts_with("ended:"))
    }

    /// Every file below `docs/`, sorted: what an end must not move.
    fn files(r: &Repo) -> Vec<String> {
        fn walk(root: &Path, rel: &str, out: &mut Vec<String>) {
            for e in std::fs::read_dir(root.join(rel)).unwrap().flatten() {
                let name = format!("{rel}/{}", e.file_name().to_str().unwrap());
                if e.file_type().unwrap().is_dir() {
                    walk(root, &name, out);
                } else {
                    out.push(name);
                }
            }
        }
        let mut out = Vec::new();
        walk(r.path(), "docs", &mut out);
        out.sort();
        out
    }

    fn root_text(r: &Repo) -> String {
        open_root(r.path(), Err("none"), today(), false)
            .unwrap()
            .stdout
    }

    #[test]
    fn end_on_a_stream_with_an_open_entry_refuses_and_prints_that_entry() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-done", "done");
        entry(&r, "s", "2026-11-17-still-going", "open");
        let before = readme(&r, "s");
        let out = end_of(&r, "s", false);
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
        assert_eq!(readme(&r, "s"), before, "nothing written");
        // The control: closing it lets the same stream end, so the refusal was the open entry.
        entry(&r, "s", "2026-11-17-still-going", "done");
        let out = end_of(&r, "s", false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(has_ended(&r, "s"));
    }

    #[test]
    fn end_on_a_stream_with_an_entry_file_that_does_not_parse_refuses_and_prints_it() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-fine", "done");
        r.write(
            "docs/boxes/s/s/2026-11-17-broken.md",
            "---\ntitle: no other field\n---\n",
        );
        let out = end_of(&r, "s", false);
        assert_eq!(out.code, 2, "{out:?}");
        let first = out.stdout.lines().next().unwrap();
        assert!(
            first.contains("docs/boxes/s/s/2026-11-17-broken.md")
                && first.contains("cannot be judged"),
            "{out:?}"
        );
        assert!(!has_ended(&r, "s"), "nothing written");
        // The control: a parsable terminal entry in its place lets the stream end.
        entry(&r, "s", "2026-11-17-broken", "done");
        assert_eq!(end_of(&r, "s", false).code, 0);
    }

    #[test]
    fn end_on_a_stream_with_an_unreadable_entry_file_refuses_and_prints_it() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-fine", "done");
        std::fs::write(
            r.path().join("docs/boxes/s/s/2026-11-17-bytes.md"),
            [0xff, 0xfe, b'\n'],
        )
        .unwrap();
        let out = end_of(&r, "s", false);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .lines()
                .next()
                .unwrap()
                .contains("docs/boxes/s/s/2026-11-17-bytes.md"),
            "{out:?}"
        );
        assert!(!has_ended(&r, "s"));
    }

    #[test]
    fn end_on_a_stream_with_every_entry_terminal_writes_ended_and_every_path_and_key_stays() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-one", "done");
        entry(&r, "s", "2026-11-18-two", "done");
        let before = load_collection_dir(r.path(), &dir("s")).unwrap();
        let paths = files(&r);
        let out = end_of(&r, "s", false);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout.lines().next().unwrap(),
            "docs/boxes/s/s/readme.md: ended: 2026-11-22"
        );
        assert_eq!(files(&r), paths, "no file moved, none was made");
        let after = load_collection_dir(r.path(), &dir("s")).unwrap();
        assert!(after.tree.problems.is_empty(), "{:?}", after.tree.problems);
        assert_eq!(after.address, before.address);
        assert!(after.node().ended, "the stream reads as ended");
        assert_eq!(after.schema().ended, NaiveDate::from_ymd_opt(2026, 11, 22));
        let entry_keys = |c: &LoadedCollection| -> Vec<String> {
            c.node().entries.iter().map(|e| e.key.to_string()).collect()
        };
        assert_eq!(entry_keys(&after), entry_keys(&before));
        assert_eq!(entry_keys(&after).len(), 2);
    }

    #[test]
    fn end_on_an_empty_stream_ends_it() {
        let r = Repo::new();
        stream(&r, "s", "");
        let out = end_of(&r, "s", false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(has_ended(&r, "s"));
    }

    #[test]
    fn end_on_a_ledger_is_refused() {
        let r = Repo::new();
        r.ledger("l");
        let before = std::fs::read_to_string(r.path().join("docs/boxes/l/l/readme.md")).unwrap();
        let out = end_of(&r, "l", false);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .starts_with("NOT DONE — `l/l` is a ledger, and a ledger has no end"),
            "{out:?}"
        );
        assert_eq!(
            std::fs::read_to_string(r.path().join("docs/boxes/l/l/readme.md")).unwrap(),
            before,
            "nothing written"
        );
    }

    #[test]
    fn end_names_a_stream_that_has_ended_already() {
        let r = Repo::new();
        stream(&r, "s", "");
        assert_eq!(end_of(&r, "s", false).code, 0);
        let once = readme(&r, "s");
        let out = end_of(&r, "s", false);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .contains("the stream `s/s` has ended already, on 2026-11-22"),
            "{out:?}"
        );
        assert_eq!(readme(&r, "s"), once, "no second line");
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
    async fn end_in_a_linked_worktree_is_refused() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-one", "done");
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let wt = r.path().join("wt");
        git(r.path(), &["worktree", "add", "-q", wt.to_str().unwrap()]);
        let main = crate::util::fs::to_forward_slash(&std::fs::canonicalize(r.path()).unwrap());
        let before = std::fs::read_to_string(wt.join("docs/boxes/s/s/readme.md")).unwrap();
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
        assert_eq!(
            std::fs::read_to_string(wt.join("docs/boxes/s/s/readme.md")).unwrap(),
            before,
            "nothing written"
        );
    }

    #[test]
    fn end_prints_the_commit_line_of_the_readme_and_commits_nothing() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-one", "done");
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let out = end_of(&r, "s", false);
        assert_eq!(out.code, 0, "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines.len(), 2, "{out:?}");
        let rel = "docs/boxes/s/s/readme.md";
        assert_eq!(lines[0], format!("{rel}: ended: 2026-11-22"));
        assert_eq!(
            lines[1],
            format!(
                "git add -- {rel} && git commit -m 'docs(trackers): s/s: ended 2026-11-22' -- {rel}"
            )
        );
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head, "no commit");
        assert_eq!(git(r.path(), &["diff", "--cached", "--name-only"]), "");
        // The printed line runs as printed, and commits the readme alone.
        let line = lines[1].replace(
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
        assert_eq!(
            git(r.path(), &["show", "--name-only", "--format=", "HEAD"]),
            rel
        );
        assert_eq!(git(r.path(), &["status", "--porcelain"]), "");
        // `--json` carries the same.
        let r2 = Repo::new();
        stream(&r2, "s", "");
        let v: Value = serde_json::from_str(&end_of(&r2, "s", true).stdout).unwrap();
        assert_eq!(v["done"], true, "{v}");
        assert_eq!(v["address"], "s/s", "{v}");
        assert_eq!(v["path"], rel, "{v}");
        assert_eq!(v["ended"], "2026-11-22", "{v}");
        assert!(
            v["commit"].as_str().unwrap().starts_with("git add -- "),
            "{v}"
        );
    }

    /// The line goes after the `exit_when` entry, whatever shape that entry has; every other
    /// byte stays.
    #[test]
    fn the_ended_line_is_spliced_after_exit_when_and_every_other_byte_stays() {
        let day = NaiveDate::from_ymd_opt(2026, 11, 24).unwrap();
        for (before, after) in [
            (
                "---\ntitle: S\nexit_when: it ships\nstale_after: 14d\n---\nBody.\n",
                "---\ntitle: S\nexit_when: it ships\nended: 2026-11-24\nstale_after: 14d\n---\nBody.\n",
            ),
            // A folded value: its indented lines belong to it.
            (
                "---\nexit_when: >\n  it ships\n  and stays\n# a comment\nlifetime: stream\n---\n",
                "---\nexit_when: >\n  it ships\n  and stays\nended: 2026-11-24\n# a comment\nlifetime: stream\n---\n",
            ),
            // The last key of the block, with hand formatting kept.
            (
                "---\ntitle:   \"S\"   # kept\nexit_when: 'done'\n---\n",
                "---\ntitle:   \"S\"   # kept\nexit_when: 'done'\nended: 2026-11-24\n---\n",
            ),
            // Line breaks of the file are kept.
            (
                "---\r\nexit_when: x\r\n---\r\nBody.\r\n",
                "---\r\nexit_when: x\r\nended: 2026-11-24\r\n---\r\nBody.\r\n",
            ),
            // A block value with a blank line inside: the indented line after it belongs to it.
            (
                "---\nexit_when: |\n  a\n\n  b\nlifetime: stream\n---\n",
                "---\nexit_when: |\n  a\n\n  b\nended: 2026-11-24\nlifetime: stream\n---\n",
            ),
            // No exit_when: before the closing line.
            (
                "---\ntitle: S\n---\n",
                "---\ntitle: S\nended: 2026-11-24\n---\n",
            ),
        ] {
            assert_eq!(with_ended(before, day).as_deref(), Some(after), "{before:?}");
        }
        assert_eq!(with_ended("no frontmatter\n", day), None);
        assert_eq!(with_ended("---\ntitle: open block\n", day), None);
    }

    #[test]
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
        // A stream that ended is not offered again, and is no longer listed.
        assert_eq!(end_of(&r, "e", false).code, 0);
        let text = root_text(&r);
        assert!(text.contains("\ncan end: a\n"), "{text}");
        assert!(!text.contains("  e (stream)"), "{text}");
        // A root with no stream that can end has no such line.
        let none = Repo::new();
        stream(&none, "b", "");
        assert!(!root_text(&none).contains("can end:"));
    }

    #[test]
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
            &format!("{}/readme.md", dir(key)),
            "---\ntitle: S\nlifetime: stream\nentry_kinds: [f, bug]\nstatuses: {open: open, done: terminal, fixed: terminal, mitigated: terminal}\ninitial_status: open\nexit_when: it ships\n---\nThe readme body.\n",
        );
        r.write(
            &format!("{}/2026-11-17-a-bug.md", dir(key)),
            &format!(
                "---\nentry_kind: bug\ntitle: a bug\nstatus: {status}\nstatus_since: 2026-11-17\ncreated: 2026-11-17\n{extra_frontmatter}---\nBody.\n"
            ),
        );
    }

    #[test]
    fn end_on_a_stream_with_a_fixed_bug_and_no_fix_pair_refuses_and_a_fix_pair_lets_it_end() {
        let r = Repo::new();
        bug_stream(&r, "s", "fixed", "");
        let out = end_of(&r, "s", false);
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
        assert!(!has_ended(&r, "s"), "nothing written");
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
        assert_eq!(end_of(&r, "s", false).code, 0);
        // `mitigated` is guarded the same way, and `no_fix_commit:` is a pair.
        let r = Repo::new();
        bug_stream(&r, "m", "mitigated", "");
        assert_eq!(end_of(&r, "m", false).code, 2);
        bug_stream(&r, "m", "mitigated", "no_fix_commit: doc note only\n");
        assert_eq!(end_of(&r, "m", false).code, 0);
    }

    #[test]
    fn a_status_the_readme_does_not_declare_counts_as_open() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-odd", "zzz");
        let out = end_of(&r, "s", false);
        assert_eq!(out.code, 2, "{out:?}");
        let first = out.stdout.lines().next().unwrap();
        assert!(
            first.contains("2026-11-17-odd.md") && first.contains("status `zzz`"),
            "named as an open entry, not as an unreadable file: {out:?}"
        );
        assert!(!first.contains("cannot be judged"), "{out:?}");
        assert!(!root_text(&r).contains("can end:"));
        assert!(!has_ended(&r, "s"));
    }

    #[test]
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
    fn the_refusals_that_had_no_next_step_name_one() {
        let r = Repo::new();
        let out = end_of(&r, "nosuch", false);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("codescout box <box>/<collection> end"),
            "{out:?}"
        );
        stream(&r, "s", "");
        assert_eq!(end_of(&r, "s", false).code, 0);
        let out = end_of(&r, "s", false);
        assert!(out.stdout.contains("has ended already"), "{out:?}");
        assert!(
            out.stdout.contains("codescout box s/s list --all"),
            "{out:?}"
        );
    }

    /// The verb copy and the state folder a collection keeps beside its entries, written the way
    /// `box new` and a verb run write them. Returns `(scripts, state)`, repo-relative.
    fn verb_copy(r: &Repo, key: &str) -> (String, String) {
        let scripts = format!(".codescout/box/scripts/{key}/{key}");
        let state = format!(".codescout/box/state/{key}/{key}");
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
    fn end_releases_the_verb_copy_and_the_state_folder_of_the_collection() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-one", "done");
        let (scripts, state) = verb_copy(&r, "s");
        commit_at(&r, ".", "2026-11-17T00:00:00Z");
        let out = end_of(&r, "s", false);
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
        // The printed line stages the removal too, so the tree is clean once it ran.
        let line = out.stdout.lines().nth(1).unwrap();
        assert!(
            line.starts_with(&format!("git add -- {}/readme.md {scripts} && ", dir("s"))),
            "{out:?}"
        );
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
        assert_eq!(git(r.path(), &["status", "--porcelain"]), "");
        let committed = git(
            r.path(),
            &["show", "--name-status", "--no-renames", "--format=", "HEAD"],
        );
        assert!(
            committed.contains("D\t.codescout/box/scripts/s/s/sweep.py"),
            "{committed}"
        );
    }

    #[test]
    fn end_leaves_a_verb_copy_git_does_not_hold_and_names_it() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-one", "done");
        let (scripts, state) = verb_copy(&r, "s");
        let out = end_of(&r, "s", false);
        assert_eq!(out.code, 0, "the stream still ends: {out:?}");
        assert!(has_ended(&r, "s"));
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
        let out = end_of(&r, "s", false);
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
    fn end_says_nothing_of_folders_a_collection_does_not_have() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-one", "done");
        let out = end_of(&r, "s", true);
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert!(
            v.get("released").is_none() && v.get("left").is_none(),
            "{v}"
        );
        let p = Repo::new();
        stream(&p, "s", "");
        entry(&p, "s", "2026-11-17-one", "done");
        let out = end_of(&p, "s", false);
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
        let out = end_of(&r, "s", true);
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["released"], serde_json::json!([scripts, state]), "{v}");
        assert!(v.get("left").is_none(), "{v}");
        let p = Repo::new();
        stream(&p, "s", "");
        entry(&p, "s", "2026-11-17-one", "done");
        let (scripts, _) = verb_copy(&p, "s");
        let out = end_of(&p, "s", true);
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["left"].as_array().unwrap().len(), 1, "{v}");
        assert!(v["left"][0].as_str().unwrap().contains(&scripts), "{v}");
    }

    /// `end` moves no file, so the files of the entries stay where they are and keep their state:
    /// the ended collection reads them as the live one did, and `check` finds nothing.
    #[test]
    fn end_leaves_the_files_of_the_entries_where_they_are() {
        use super::super::files::{entry_files, file_report, FileReport};
        let r = Repo::new();
        r.write(".gitignore", ".hidden/\n");
        stream(&r, "s", "");
        let k = "2026-11-17-one";
        entry(&r, "s", k, "done");
        r.write(&format!("{}/files/{k}/a.py", dir("s")), "A");
        r.write(&format!("{}/.hidden/{k}/b.pdf", dir("s")), "B");
        let before = files(&r);
        let out = end_of(&r, "s", false);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(files(&r), before, "no file moved");
        let listed: Vec<(String, bool)> = entry_files(r.path(), &dir("s"), k)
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
        let loaded = load_collection_dir(r.path(), &dir("s")).unwrap();
        assert!(
            loaded.tree.problems.is_empty(),
            "{:?}",
            loaded.tree.problems
        );
        assert_eq!(file_report(r.path(), &loaded), FileReport::default());
        assert!(!out.stdout.contains(".hidden"), "{out:?}");
    }
}
