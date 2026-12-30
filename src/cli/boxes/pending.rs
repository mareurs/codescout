//! What the views of `codescout box` show of the batched boxes, and the sweep every call makes.
//!
//! A batched box records its writes and a flush commits them at the end of a turn
//! ([`super::flush`]). Two things must not stay unseen in between: records that wait, and paths
//! that a flush cannot commit (stuck). [`read`] lists both for the views, read-only: it takes no
//! lock, commits nothing and removes no record. [`sweep`] is the other half: every call in a
//! checkout first flushes the chains of sessions that are gone ([`Flusher::DeadSweep`]), so
//! records never pile up behind a session that was killed. A checkout holds its own records: a call
//! in a linked worktree reads and sweeps that worktree's folder, and never the main checkout's.
//!
//! Neither costs anything where nothing is batched: both return before any registry, git or lock
//! use when `.codescout/box/state/batched/` does not exist.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{json, Value};

use super::batch::{self, Verdict, BATCH_DIR};
use super::flush::{
    flush, head_commit, held_once, hold_exists, readme_once, run_lines, swept_sessions, verdict_of,
    Flusher,
};
use super::guard::BranchGuard;
use super::liveness::liveness_from;
use super::open::one_line_bytes;
use super::{Answer, BoxArgs};
use crate::cli::hot_view::{one_line, Outcome};

/// How many lines of each kind the root view shows, and how long one may be: the root view has a
/// byte cap ([`super::open::ROOT_VIEW_CAP`]).
const ROOT_SHOWN: usize = 3;
const ROOT_LINE_BYTES: usize = 240;

/// What the views say of the batched boxes.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Pending {
    /// `(session id, records)` for each session that has records, in id order.
    pub sessions: Vec<(String, usize)>,
    /// `(session id, reason)` of the last flush of a session with records that did not end clean
    /// (`failed` or `stands`), kept by that flush.
    pub failures: Vec<(String, String)>,
    /// `(path, reason)` for each chain a flush would leave alone; the reason names the hand commit.
    pub stuck: Vec<(String, String)>,
    /// `(session file name, 1-based line)` of each line that is not a record.
    pub torn: Vec<(String, usize)>,
    /// Lines that say why the state could not be read in full; each starts with `sweep: `.
    pub notes: Vec<String>,
}

/// The pending records and the stuck paths of the repository at `root`, judged against its current
/// `HEAD` and working tree: the inputs a flush uses. Nothing is written. A state that cannot be
/// read is a note, never an error: a view always works.
pub(super) fn read(root: &Path) -> Pending {
    // The guard comes first: a checkout with no batched box does no git call and no registry load.
    if !root.join(BATCH_DIR).is_dir() {
        return Pending::default();
    }
    let set = match batch::read_records(root) {
        Ok(set) => set,
        Err(e) => {
            return Pending {
                notes: vec![format!("sweep: pending records not read: {}", one_line(&e))],
                ..Pending::default()
            }
        }
    };
    let mut out = Pending {
        sessions: set
            .by_session
            .iter()
            .filter(|(_, records)| !records.is_empty())
            .map(|(sid, records)| (sid.clone(), records.len()))
            .collect(),
        torn: set.torn.clone(),
        ..Pending::default()
    };
    out.failures = batch::read_last(root)
        .into_iter()
        .filter(|(sid, _)| out.sessions.iter().any(|(s, _)| s == sid))
        .map(|(sid, last)| (sid, format!("{}: {}", last.kind, last.reason)))
        .collect();
    let all = batch::chains(&set);
    if all.is_empty() {
        return out;
    }
    let base = match head_commit(root) {
        Ok(base) => base,
        Err(e) => {
            out.notes.push(format!(
                "sweep: stuck paths not judged, HEAD is unreadable: {}",
                one_line(&e)
            ));
            return out;
        }
    };
    // Each session's hold and each collection folder's readmes are looked up once.
    let held = held_once(|sid: &str| hold_exists(root, sid));
    let missing_readme = readme_once(root, &base);
    for chain in &all {
        if let Verdict::Stuck(why) =
            verdict_of(root, &base, chain, &held, &missing_readme, batch::blob_read)
        {
            out.stuck.push((chain.path.clone(), why));
        }
    }
    BranchGuard::new(root).settle_stuck(&mut out.stuck);
    out
}

/// The root view's line for one stuck path, at most [`ROOT_LINE_BYTES`]. A line that is too long
/// gives up words, never a part of the hand commit: `git commit -m …` without its `-- <path>`
/// commits what a peer staged. What is wrong is clipped first; when the path leaves no room for the
/// command, the line says where both commands are, and names no `git diff` of its own: a plain one is
/// empty for a new entry. Each form with a hand commit says that the diff comes first.
fn root_stuck_line(path: &str, why: &str) -> String {
    // The `--project` of the pointer comes on top, so that no clip cuts it.
    let cap = ROOT_LINE_BYTES + super::box_command().len() - "codescout box".len();
    let whole = format!("stuck: {path}: {why}");
    if whole.len() <= cap {
        return one_line_bytes(&whole, cap);
    }
    let head = format!("stuck: {path}: ");
    let Some((what, diff, commit)) = batch::split_advice(why, path) else {
        let line = format!("{head}{}", batch::with_short_diff(why, path));
        return one_line_bytes(&line, cap);
    };
    let pointer = format!(
        "read its diff, then commit: commands in {} --json",
        super::box_command()
    );
    let pointer = pointer.as_str();
    let command = format!("read {diff}, then: {commit}");
    let fits = |way: &&str| head.len() + way.len() <= cap;
    let way = [command.as_str(), pointer]
        .into_iter()
        .find(fits)
        .unwrap_or(pointer);
    // Less room than this shows no word of what is wrong.
    const LEAST: usize = 16;
    let room = cap.saturating_sub(head.len() + way.len() + "; ".len());
    let line = match room >= LEAST {
        true => format!("{head}{}; {way}", one_line_bytes(what, room)),
        false => format!("{head}{way}"),
    };
    one_line_bytes(&line, cap)
}

impl Pending {
    /// What the last flush of `sid` left unsaid to the agent, when it did not end clean.
    fn failure_of(&self, sid: &str) -> Option<&str> {
        self.failures
            .iter()
            .find(|(s, _)| s == sid)
            .map(|(_, why)| why.as_str())
    }

    /// The stuck paths inside the folder `dir` (repo-relative) of a box.
    fn stuck_in(&self, dir: &str) -> impl Iterator<Item = &(String, String)> {
        let prefix = format!("{}/", dir.trim_end_matches('/'));
        self.stuck
            .iter()
            .filter(move |(path, _)| path.starts_with(&prefix))
    }

    fn stuck_json<'a>(stuck: impl Iterator<Item = &'a (String, String)>) -> Value {
        Value::Array(
            stuck
                .map(|(path, reason)| json!({"path": path, "reason": reason}))
                .collect(),
        )
    }

    /// The lines of the root view: `pending:` per session, `stuck:` per path ([`root_stuck_line`]),
    /// the torn lines and the notes, each group bounded ([`ROOT_SHOWN`] lines, each clipped), so the
    /// root view's byte cap holds; a group that has more says how many it left out, and the root
    /// view's JSON has them all. Empty when nothing waits.
    pub(super) fn root_text(&self) -> String {
        let mut t = String::new();
        for (sid, n) in self.sessions.iter().take(ROOT_SHOWN) {
            t.push_str(&format!(
                "pending: {n} records of session {}\n",
                super::Session::short_label(sid)
            ));
            if let Some(why) = self.failure_of(sid) {
                let line = format!("flush failed: {why}");
                t.push_str(&format!("{}\n", one_line_bytes(&line, ROOT_LINE_BYTES)));
            }
        }
        if let Some(more) = self
            .sessions
            .len()
            .checked_sub(ROOT_SHOWN)
            .filter(|n| *n > 0)
        {
            t.push_str(&format!("pending: and {more} more sessions\n"));
        }
        for (path, why) in self.stuck.iter().take(ROOT_SHOWN) {
            t.push_str(&format!("{}\n", root_stuck_line(path, why)));
        }
        if let Some(more) = self.stuck.len().checked_sub(ROOT_SHOWN).filter(|n| *n > 0) {
            t.push_str(&format!(
                "stuck: and {more} more paths ({} --json)\n",
                super::box_command()
            ));
        }
        for (file, line) in self.torn.iter().take(ROOT_SHOWN) {
            t.push_str(&format!("torn: {file}:{line} skipped\n"));
        }
        if let Some(more) = self.torn.len().checked_sub(ROOT_SHOWN).filter(|n| *n > 0) {
            t.push_str(&format!("torn: and {more} more lines skipped\n"));
        }
        for note in self.notes.iter().take(ROOT_SHOWN) {
            t.push_str(&format!("{}\n", one_line_bytes(note, ROOT_LINE_BYTES)));
        }
        t
    }

    /// The one line that stands for [`Pending::root_text`] when the root view has no room for it;
    /// empty when nothing waits.
    pub(super) fn root_summary(&self) -> String {
        if self.root_text().is_empty() {
            return String::new();
        }
        let records: usize = self.sessions.iter().map(|(_, n)| n).sum();
        format!(
            "pending: {records} records in {} sessions; stuck: {} paths ({} --json)\n",
            self.sessions.len(),
            self.stuck.len(),
            super::box_command()
        )
    }

    /// Add the root view's keys to its JSON object: `pending` and `stuck` always; `torn` and
    /// `sweep` (the notes) only when there are some.
    pub(super) fn root_json(&self, value: &mut Value) {
        value["pending"] = Value::Array(
            self.sessions
                .iter()
                .map(|(sid, n)| match self.failure_of(sid) {
                    Some(why) => json!({"session": sid, "records": n, "flush_failed": why}),
                    None => json!({"session": sid, "records": n}),
                })
                .collect(),
        );
        value["stuck"] = Self::stuck_json(self.stuck.iter());
        if !self.torn.is_empty() {
            value["torn"] = Value::Array(
                self.torn
                    .iter()
                    .map(|(file, line)| json!({"file": file, "line": line}))
                    .collect(),
            );
        }
        if !self.notes.is_empty() {
            value["sweep"] = json!(self.notes);
        }
    }

    /// The lines at the end of a box's view: its own stuck paths, then the notes.
    pub(super) fn box_text(&self, dir: &str) -> String {
        let mut t = String::new();
        for (path, why) in self.stuck_in(dir) {
            t.push_str(&format!("stuck: {path}: {why}\n"));
        }
        for note in &self.notes {
            t.push_str(&format!("{note}\n"));
        }
        t
    }

    /// Add the box view's keys to its JSON object: `stuck` always, `sweep` when there are notes.
    pub(super) fn box_json(&self, dir: &str, value: &mut Value) {
        value["stuck"] = Self::stuck_json(self.stuck_in(dir));
        if !self.notes.is_empty() {
            value["sweep"] = json!(self.notes);
        }
    }
}

// ---- the sweep ----------------------------------------------------------------------------------

/// The sweep of one `codescout box` call: the lines to show. A call that is `flush` sweeps already,
/// a call that is `migrate` commits nothing and writes nothing in its dry run, so no sweep commits
/// before it, a call that is `scratch` writes only outside the checkout and runs no git command, so
/// no sweep commits for it, a read-only `--json` call is strictly side-effect-free and never
/// sweeps, and a call whose root cannot be resolved is the call's own refusal.
pub(super) async fn sweep(args: &BoxArgs, cwd: &Path) -> Vec<String> {
    if super::flush::is_flush(args)
        || super::migrate::is_migrate(args)
        || super::scratch::is_scratch(args)
        || super::is_read_only_json(args)
    {
        return Vec::new();
    }
    let Ok(root) = super::project_root(args, cwd) else {
        return Vec::new();
    };
    sweep_at(&root, crate::platform::home_dir(), SystemTime::now()).await
}

/// [`sweep`] for the checkout at `root`, with the home directory whose registry says which
/// sessions are live and `now` for the quiet hour. The lines are the words of the flush of the
/// sessions that are gone, each starting with `sweep: `; a sweep that failed is one such line, never
/// an error. Stuck paths are not repeated here: the views list them.
///
/// It takes no lock itself. What a flush would do is read first, without the lock: a session is due
/// when its file is quiet and the registry does not call it live, and a flush is called only when
/// a chain of a due session is eligible or done. A dead session whose chains are stuck or held,
/// or whose file holds no record, would make every call wait for the lock and drop the result.
pub(super) async fn sweep_at(root: &Path, home: Option<PathBuf>, now: SystemTime) -> Vec<String> {
    if !root.join(BATCH_DIR).is_dir() {
        return Vec::new();
    }
    let failed = |e: &anyhow::Error| vec![format!("sweep: {}", one_line(e))];
    let set = match batch::read_records(root) {
        Ok(set) => set,
        Err(e) => return failed(&e),
    };
    if set.by_session.is_empty() {
        return Vec::new();
    }
    let liveness = liveness_from(home);
    let due = match swept_sessions(root, &set, &*liveness, now) {
        Ok(due) if due.is_empty() => return Vec::new(),
        Ok(due) => due,
        Err(e) => return failed(&e),
    };
    // The chains a flush of the due sessions would take, each judged as the flush judges it.
    let taken: Vec<_> = batch::chains(&set)
        .into_iter()
        .filter(|c| c.records.iter().any(|r| due.contains(&r.session)))
        .collect();
    if taken.is_empty() {
        return Vec::new();
    }
    let base = match head_commit(root) {
        Ok(base) => base,
        Err(e) => return failed(&e),
    };
    let held = held_once(|sid: &str| hold_exists(root, sid));
    let missing_readme = readme_once(root, &base);
    let worth_a_flush = taken.iter().any(|c| {
        !matches!(
            verdict_of(root, &base, c, &held, &missing_readme, batch::blob_read),
            Verdict::Stuck(_)
        )
    });
    if !worth_a_flush {
        return Vec::new();
    }
    let held = |sid: &str| hold_exists(root, sid);
    match flush(root, &Flusher::DeadSweep, &*liveness, &held, now).await {
        Ok(mut report) => {
            report.stuck.clear();
            let mut lines = Vec::new();
            run_lines(&report, true, &mut lines);
            lines
        }
        Err(e) => failed(&e),
    }
}

/// Put the sweep's `lines` where the call's reader sees them: [`attach_lines`] under the key
/// `"sweep"`.
pub(super) fn attach(args: &BoxArgs, out: &mut Outcome, lines: &[String]) {
    attach_lines(args, out, "sweep", lines);
}

/// Put `lines` where the call's reader sees them. A view (the root or a box, shown) carries them as
/// its last lines, or as the array `key` under `--json`; any other call prints them on stderr, so
/// its stdout and its exit code stay the script's or the command's own.
pub(super) fn attach_lines(args: &BoxArgs, out: &mut Outcome, key: &str, lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    if super::answer_of(args) == Answer::View && out.code == 0 {
        if super::wants_json(args) {
            if let Ok(Value::Object(mut map)) = serde_json::from_str::<Value>(&out.stdout) {
                let mut all: Vec<Value> = match map.remove(key) {
                    Some(Value::Array(a)) => a,
                    _ => Vec::new(),
                };
                all.extend(lines.iter().map(|l| json!(l)));
                map.insert(key.into(), Value::Array(all));
                out.stdout = format!("{}\n", Value::Object(map));
                return;
            }
        } else {
            if !out.stdout.ends_with('\n') {
                out.stdout.push('\n');
            }
            for l in lines {
                out.stdout.push_str(l);
                out.stdout.push('\n');
            }
            return;
        }
    }
    for l in lines {
        eprintln!("{l}");
    }
}

#[cfg(test)]
pub(super) mod fixtures {
    use super::super::batch::{self, BatchRecord};
    use super::super::commit::tests::T;
    use std::path::Path;
    use std::time::{Duration, UNIX_EPOCH};

    /// A valid record time `n` seconds past a fixed minute.
    fn at(n: u64) -> String {
        batch::record_time(UNIX_EPOCH + Duration::from_secs(1_700_000_000 + n))
    }

    /// One write to `rel` by session `sid` as a batched verb of the box `l` makes it: the file is
    /// written (`None`: removed) and the record names the blob before and after.
    pub(in crate::cli::boxes) fn write_as(t: &T, sid: &str, rel: &str, text: Option<&str>, n: u64) {
        write_in(t.repo.path(), sid, rel, text, n)
    }

    /// [`write_as`] in the checkout at `root`, which need not be the main checkout of the repository:
    /// the record goes to that checkout's own state folder.
    pub(in crate::cli::boxes) fn write_in(
        root: &Path,
        sid: &str,
        rel: &str,
        text: Option<&str>,
        n: u64,
    ) {
        let pre = batch::blob_of(root, rel).unwrap();
        match text {
            Some(s) => {
                let file = root.join(rel);
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, s).unwrap();
            }
            None => std::fs::remove_file(root.join(rel)).unwrap(),
        }
        let post = batch::blob_of(root, rel).unwrap();
        batch::record_write(
            root,
            &BatchRecord {
                box_key: "l".into(),
                path: rel.into(),
                verb: "new".into(),
                pre,
                post,
                session: sid.into(),
                pid: Some(7),
                at: at(n),
            },
        )
        .unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::{write_as, write_in};
    use super::*;
    use crate::cli::boxes::commit::tests::{readme_line, repo_with_readme, T};
    use std::time::Duration;

    const A: &str = "docs/boxes/l/l/a.md";

    fn repo() -> T {
        repo_with_readme(&readme_line("commit: batched\n"))
    }

    fn later() -> SystemTime {
        SystemTime::now() + Duration::from_secs(2 * 3600)
    }

    fn record_file(t: &T, sid: &str) -> PathBuf {
        t.repo.path().join(BATCH_DIR).join(format!("{sid}.jsonl"))
    }

    fn commits(t: &T) -> usize {
        t.g(&["rev-list", "--count", "HEAD"]).parse().unwrap()
    }

    // ---- the stuck lines ------------------------------------------------------------------------

    /// The three reasons that end in the hand commit, for `path`, as [`batch::judge`] and
    /// [`batch::naming_last_commit`] write them.
    fn reasons_with_commit(path: &str) -> Vec<String> {
        reasons_from(path, None)
    }

    /// [`reasons_with_commit`] for a reader who is `away` from the root.
    fn reasons_from(path: &str, away: Option<&Path>) -> Vec<String> {
        use crate::cli::boxes::batch::{BatchRecord, Blob, Chain};
        let id = |s: &str| Blob::Id(s.repeat(40));
        let chain = |links: &[(&str, &str)]| Chain {
            path: path.to_string(),
            records: links
                .iter()
                .map(|(pre, post)| BatchRecord {
                    box_key: "l".into(),
                    path: path.to_string(),
                    verb: "edit".into(),
                    pre: id(pre),
                    post: id(post),
                    session: "s1".into(),
                    pid: None,
                    at: batch::record_time(std::time::UNIX_EPOCH),
                })
                .collect(),
        };
        [
            (chain(&[("h", "a")]), "h", "e"),
            (chain(&[("h", "a")]), "p", "a"),
            (chain(&[("h", "a"), ("x", "b")]), "h", "b"),
        ]
        .into_iter()
        .map(|(c, head, work)| {
            match batch::judge_away(&c, &id(head), &id(work), &|_| false, away) {
                Verdict::Stuck(why) if c.since(&id(head)).is_none() => {
                    batch::naming_last_commit(why, path, || {
                        Some("abc1234 2026-12-10 docs: a subject of some length".to_string())
                    })
                }
                Verdict::Stuck(why) => why,
                other => panic!("{other:?}"),
            }
        })
        .collect()
    }

    fn root_stuck_line(path: &str, why: &str) -> String {
        let pending = Pending {
            stuck: vec![(path.to_string(), why.to_string())],
            ..Pending::default()
        };
        let text = pending.root_text();
        let line = text.strip_suffix('\n').expect("one line").to_string();
        assert!(!line.contains('\n'), "{text}");
        assert!(
            line.len() <= ROOT_LINE_BYTES,
            "{} bytes: {line}",
            line.len()
        );
        line
    }

    // mutation: clip the line from its end, clip the command in the middle, or drop the `git diff`.
    // A cut command is worse than none: without its `-- <path>` it commits what a peer staged.
    #[test]
    fn a_root_stuck_line_keeps_the_whole_command_or_says_where_it_is() {
        // The longest path of an entry in this repository on 2026-12-29.
        const LONGEST: usize = 166;
        let (mut whole, mut pointed) = (0, 0);
        for len in 8..=300 {
            for unit in ["a", "ă", "a b"] {
                let path = format!("d/{}.md", unit.repeat(len / unit.len()));
                let quoted = super::super::promote::quoted(&path);
                let message = super::super::promote::quoted(&format!("docs: {path}"));
                let commit = format!("git add -- {quoted} && git commit -m {message} -- {quoted}");
                for why in reasons_with_commit(&path) {
                    assert!(why.ends_with(&commit), "control: {why}");
                    let line = root_stuck_line(&path, &why);
                    if line.contains("git add") {
                        assert!(line.ends_with(&commit), "{line}");
                        assert!(line.contains("`git diff"), "{line}");
                        assert!(line.starts_with(&format!("stuck: {path}: ")), "{line}");
                        whole += 1;
                    } else if path.len() <= LONGEST {
                        assert!(line.starts_with(&format!("stuck: {path}: ")), "{line}");
                        assert!(line.contains("read its diff, then commit: "), "{line}");
                        assert!(line.ends_with("codescout box --json"), "{line}");
                        assert!(!line.contains("git diff"), "a plain one: {line}");
                        // The command is left out only where it has no room.
                        let diff = match why.contains("`git diff a") {
                            true => "its `git diff aaaaaaaaaaaa`",
                            false => "its `git diff pppppppppppp`",
                        };
                        let least = format!("stuck: {path}: read {diff}, then: {commit}");
                        assert!(least.len() > ROOT_LINE_BYTES, "{line}");
                        pointed += 1;
                    } else {
                        assert!(line.starts_with("stuck: d/"), "{line}");
                    }
                    assert!(
                        !line.contains("git commit") || line.ends_with(&commit),
                        "{line}"
                    );
                }
            }
        }
        assert!(whole > 100 && pointed > 100, "{whole} {pointed}");
    }

    // mutation: keep the plain cap for a line whose pointer names a project.
    #[test]
    fn a_root_stuck_line_of_a_project_call_keeps_its_whole_pointer() {
        let path = format!("d/{}.md", "a".repeat(160));
        let why = &reasons_with_commit(&path)[0];
        let project = "p/".repeat(60);
        let pending = Pending {
            stuck: vec![(path.clone(), why.clone())],
            ..Pending::default()
        };
        let plain = pending.root_text();
        assert!(
            plain.ends_with("in codescout box --json\n"),
            "control: {plain}"
        );
        let named = super::super::in_project(Some(Path::new(&project)), || pending.root_text());
        assert_eq!(named.replace(&format!(" --project {project}"), ""), plain);
        assert_ne!(named, plain);
    }

    // mutation: cut the command of a long root, or print one command of the line without the root.
    #[test]
    fn a_root_stuck_line_away_from_the_root_keeps_the_whole_command_or_says_where_it_is() {
        let (path, mut whole, mut pointed) = ("d/a.md", 0, 0);
        for len in 1..=300 {
            for unit in ["r", "a b", " diff "] {
                let root = format!("/{}", unit.repeat(len / unit.len() + 1));
                let git = format!(
                    "git -C {}",
                    super::super::new::quoted_root(Path::new(&root))
                );
                let commit =
                    format!("{git} add -- {path} && {git} commit -m 'docs: {path}' -- {path}");
                for why in reasons_from(path, Some(Path::new(&root))) {
                    assert!(why.ends_with(&commit), "control: {why}");
                    let line = root_stuck_line(path, &why);
                    if line.contains("git -C") {
                        assert!(line.contains(&format!("read its `{git} diff ")), "{line}");
                        assert!(line.ends_with(&format!("`, then: {commit}")), "{line}");
                        whole += 1;
                    } else {
                        assert!(
                            line.ends_with(
                                "; read its diff, then commit: commands in codescout box --json"
                            ),
                            "{line}"
                        );
                        assert!(!line.contains("git diff"), "a plain one: {line}");
                        pointed += 1;
                    }
                }
            }
        }
        assert!(whole > 100 && pointed > 100, "{whole} {pointed}");
    }

    // The path of a usual entry is about 100 bytes long: its line has no room for the command, and
    // still says what is wrong, that the diff comes first, and where the command is.
    #[test]
    fn a_root_stuck_line_of_a_usual_entry_path_says_what_is_wrong() {
        let path =
            "docs/boxes/quality/frictions/2026-12-18-box-flush-leaves-stuck-an-entry-whose-head-\
                    version-came-from.md";
        assert_eq!(
            root_stuck_line(path, &reasons_with_commit(path)[0]),
            format!(
                "stuck: {path}: the working file changed after its last record; read its diff, \
                 then commit: commands in codescout box --json"
            )
        );
    }

    // mutation: add the pointer or a command to a reason that has none, or let the diff of a spent
    // branch's reason, which names the path again, push the cause off the line.
    #[test]
    fn a_root_stuck_line_without_a_command_is_clipped_at_its_end() {
        let path =
            "docs/boxes/quality/frictions/2026-12-18-box-flush-leaves-stuck-an-entry-whose-head-\
                    version-came-from.md";
        let why = format!("{path} is kept: {}", "ă".repeat(200));
        let line = root_stuck_line(path, &why);
        assert!(
            line.starts_with(&format!("stuck: {path}: {path} is kept: ")),
            "{line}"
        );
        assert!(line.ends_with('…'), "{line}");
        assert_eq!(
            root_stuck_line(path, "short"),
            format!("stuck: {path}: short")
        );

        let t = repo();
        write_as(&t, "s1", A, Some("a\n"), 1);
        t.write(A, "edited\n");
        crate::cli::boxes::guard::tests::spend(t.repo.path());
        let spent = read(t.repo.path()).stuck[0].1.replace(A, path);
        assert!(!spent.contains(" commit -m "), "control: {spent}");
        let line = root_stuck_line(path, &spent);
        assert!(
            line.contains("read its `git diff ") && line.contains("`; work is spent: "),
            "{line}"
        );
    }

    // mutation: clip the lines of a box's view like the root view's.
    #[test]
    fn the_box_view_and_both_json_views_print_the_reason_whole() {
        let path = format!("docs/boxes/l/l/{}.md", "a".repeat(150));
        for why in reasons_with_commit(&path) {
            let pending = Pending {
                stuck: vec![(path.clone(), why.clone())],
                ..Pending::default()
            };
            let dir = "docs/boxes/l/l";
            assert_eq!(pending.box_text(dir), format!("stuck: {path}: {why}\n"));
            let (mut root, mut of_box) = (json!({}), json!({}));
            pending.root_json(&mut root);
            pending.box_json(dir, &mut of_box);
            for v in [root, of_box] {
                assert_eq!(v["stuck"][0]["reason"], json!(why), "{v}");
            }
        }
    }

    // mutation: skip the sweep (return no lines before flush), or flush with `Flusher::Session`.
    #[tokio::test]
    async fn any_box_call_in_the_main_checkout_flushes_a_dead_sessions_old_records() {
        let t = repo();
        write_as(&t, "dead-1", A, Some("a\n"), 1);
        let before = commits(&t);
        // No registry (`home: None`) makes every session unknown, and `later()` is past the quiet hour.
        let lines = sweep_at(t.repo.path(), None, later()).await;
        assert_eq!(
            commits(&t),
            before + 1,
            "the sweep made one commit: {lines:?}"
        );
        assert!(
            t.g(&["show", "--name-only", "--format=", "HEAD"])
                .contains(A),
            "the entry is in the commit"
        );
        assert!(!record_file(&t, "dead-1").exists(), "its record is gone");
        assert!(
            lines
                .iter()
                .all(|l| l.starts_with("sweep: ") || l.starts_with("  ")),
            "{lines:?}"
        );
        assert!(
            lines
                .first()
                .is_some_and(|l| l.starts_with("sweep: committed 1 entries")),
            "{lines:?}"
        );
    }

    #[tokio::test]
    async fn a_session_file_changed_within_the_quiet_hour_is_left_alone() {
        let t = repo();
        write_as(&t, "dead-1", A, Some("a\n"), 1);
        let before = commits(&t);
        let lines = sweep_at(t.repo.path(), None, SystemTime::now()).await;
        assert!(lines.is_empty(), "{lines:?}");
        assert_eq!(commits(&t), before);
        assert!(record_file(&t, "dead-1").exists());
    }

    // mutation: drop `scratch::is_scratch` from the early return of `sweep`; the scratch call then
    // commits the dead session's entry.
    #[tokio::test]
    async fn a_scratch_call_sweeps_nothing_and_commits_nothing() {
        let call = |key: &str, verb: &str| BoxArgs {
            key: Some(key.into()),
            verb: Some(verb.into()),
            args: Vec::new(),
            project: None,
            json: false,
            help: false,
            root_form: false,
        };
        // A due record: its file is two hours old, and no registry knows the session.
        let due = || {
            let t = repo();
            write_as(&t, "dead-1", A, Some("a\n"), 1);
            let file = std::fs::File::options()
                .write(true)
                .open(record_file(&t, "dead-1"))
                .unwrap();
            file.set_modified(SystemTime::now() - Duration::from_secs(2 * 3600))
                .unwrap();
            t
        };
        // The control: the same record is swept by a call on a box of the checkout.
        let control = due();
        let before = commits(&control);
        let lines = sweep(&call("l", "list"), control.repo.path()).await;
        assert_eq!(
            commits(&control),
            before + 1,
            "the record is due: {lines:?}"
        );

        let t = due();
        let head = t.g(&["rev-parse", "HEAD"]);
        let lines = sweep(&call("scratch", "add"), t.repo.path()).await;
        assert!(lines.is_empty(), "no sweep: line: {lines:?}");
        assert_eq!(t.g(&["rev-parse", "HEAD"]), head, "HEAD is unmoved");
        assert!(record_file(&t, "dead-1").exists(), "the record stays");
    }

    // mutation: drop `is_read_only_json` from the early return of `sweep`; a `--json` read call
    // then commits the dead session's entry.
    #[tokio::test]
    async fn read_only_json_calls_sweep_nothing_and_commit_nothing() {
        let due = || {
            let t = repo();
            write_as(&t, "dead-1", A, Some("a\n"), 1);
            let file = std::fs::File::options()
                .write(true)
                .open(record_file(&t, "dead-1"))
                .unwrap();
            file.set_modified(SystemTime::now() - Duration::from_secs(2 * 3600))
                .unwrap();
            t
        };
        let make = |key: Option<&str>, verb: Option<&str>, args: &[&str], json: bool| BoxArgs {
            key: key.map(str::to_string),
            verb: verb.map(str::to_string),
            args: args.iter().map(|s| s.to_string()).collect(),
            project: None,
            json,
            help: false,
            root_form: false,
        };
        let t = due();
        let head = t.g(&["rev-parse", "HEAD"]);
        let reads = [
            make(None, None, &[], true),
            make(Some("l"), None, &[], true),
            make(Some("l"), Some("--full"), &[], true),
            make(Some("l"), Some("list"), &["--json"], false),
            make(Some("l"), Some("list"), &["--ready", "--json"], false),
            super::super::root::root_form(make(Some("list"), Some("--ready"), &[], true)),
            make(Some("l"), Some("show"), &["a", "--json"], false),
            make(Some("l"), Some("find"), &["a", "--json"], false),
            make(Some("decisions"), None, &["--json"], false),
            make(
                Some("decisions"),
                Some("--at"),
                &["2026-12-01", "--json"],
                false,
            ),
            make(Some("timeline"), None, &["--json"], false),
            make(
                Some("timeline"),
                Some("--since"),
                &["2026-12-01", "--json"],
                false,
            ),
            make(Some("graph"), None, &["--json"], false),
            make(Some("l"), Some("graph"), &["--json"], false),
            make(Some("l"), Some("check"), &["--json"], false),
            make(Some("l"), Some("check"), &["--garden", "--json"], false),
            super::super::root::root_form(make(Some("check"), Some("--garden"), &[], true)),
            make(
                Some("changes"),
                Some("--since"),
                &["2026-12-01", "--json"],
                false,
            ),
            make(Some("new"), None, &[], true),
        ];
        for call in &reads {
            let lines = sweep(call, t.repo.path()).await;
            assert!(lines.is_empty(), "read {call:?} swept: {lines:?}");
            assert_eq!(t.g(&["rev-parse", "HEAD"]), head, "HEAD moved on {call:?}");
            assert!(
                record_file(&t, "dead-1").exists(),
                "record gone on {call:?}"
            );
        }
        // A collection script verb named `changes` is not a core read verb and still sweeps.
        let t_script = due();
        let before_script = commits(&t_script);
        let script_lines = sweep(
            &make(Some("l"), Some("changes"), &[], true),
            t_script.repo.path(),
        )
        .await;
        assert_eq!(
            commits(&t_script),
            before_script + 1,
            "collection script verb `changes` must still sweep: {script_lines:?}"
        );
        // A `--json` write verb still sweeps.
        let before = commits(&t);
        let lines = sweep(
            &make(Some("l"), Some("add"), &["--title", "Next"], true),
            t.repo.path(),
        )
        .await;
        assert_eq!(commits(&t), before + 1, "write verb swept: {lines:?}");
        assert!(!record_file(&t, "dead-1").exists(), "record swept by write");
    }

    // mutation: leave the `linked_worktree` test in `sweep_at` (the worktree's dead records are then
    // never swept), or sweep the main checkout's records from a call made in the worktree.
    #[tokio::test]
    async fn a_box_call_in_a_linked_worktree_sweeps_that_worktrees_dead_records() {
        let t = repo();
        write_as(&t, "dead-main", "docs/boxes/l/l/main.md", Some("m\n"), 1);
        let wt = t.home.path().join("wt");
        t.g(&["worktree", "add", "-q", wt.to_str().unwrap()]);
        // A dead session's write in the worktree: the file and its record, in the worktree's own
        // state folder.
        write_in(&wt, "dead-wt", A, Some("a\n"), 2);
        let head_of = |p: &Path| {
            git2::Repository::open(p)
                .unwrap()
                .head()
                .unwrap()
                .target()
                .unwrap()
        };
        let (main_head, wt_head) = (head_of(t.repo.path()), head_of(&wt));

        let lines = sweep_at(&wt, None, later()).await;

        assert!(
            lines
                .first()
                .is_some_and(|l| l.starts_with("sweep: committed 1 entries")),
            "{lines:?}"
        );
        assert_ne!(head_of(&wt), wt_head, "the sweep committed in the worktree");
        let repo = git2::Repository::open(&wt).unwrap();
        let tree = repo.find_commit(head_of(&wt)).unwrap().tree().unwrap();
        assert!(
            tree.get_path(Path::new(A)).is_ok(),
            "the worktree's entry is in its commit"
        );
        assert!(
            !wt.join(BATCH_DIR).join("dead-wt.jsonl").exists(),
            "the worktree's record is gone"
        );
        assert_eq!(head_of(t.repo.path()), main_head, "main did not move");
        assert!(
            record_file(&t, "dead-main").exists(),
            "the main checkout's records stay"
        );
    }

    // mutation: skip the hold check for a call made in a worktree. The hold is a ref of the shared git
    // directory, so a worktree sees the hold the main checkout's tooling set.
    #[tokio::test]
    async fn a_box_call_in_a_linked_worktree_keeps_a_held_sessions_records() {
        let t = repo();
        let wt = t.home.path().join("wt");
        t.g(&["worktree", "add", "-q", wt.to_str().unwrap()]);
        write_in(&wt, "dead-wt", A, Some("a\n"), 1);
        t.g(&["update-ref", "refs/holds/dead-wt", "HEAD"]);
        let wt_head = git2::Repository::open(&wt)
            .unwrap()
            .head()
            .unwrap()
            .target()
            .unwrap();

        let lines = sweep_at(&wt, None, later()).await;

        assert!(lines.is_empty(), "{lines:?}");
        assert!(
            wt.join(BATCH_DIR).join("dead-wt.jsonl").exists(),
            "the held session's record stays"
        );
        let now = git2::Repository::open(&wt)
            .unwrap()
            .head()
            .unwrap()
            .target()
            .unwrap();
        assert_eq!(now, wt_head, "nothing is committed");
    }

    // The guard: a checkout with no batched folder returns before the registry, git or the lock.
    // Without the guard the result is the same on an empty checkout (the reader finds no folder and
    // no record), so the guard is made observable: a plain FILE at the place of the folder is no
    // batched folder, and a reader that tried to list it would fail, which a view shows as a
    // `sweep:` line.
    // mutation: drop the `is_dir` test of `read` or of `sweep_at`.
    #[tokio::test]
    async fn a_checkout_with_no_batched_folder_sweeps_nothing_and_touches_nothing() {
        let d = tempfile::tempdir().unwrap();
        let lines = sweep_at(d.path(), Some(d.path().join("no-home")), later()).await;
        assert!(lines.is_empty(), "{lines:?}");
        assert!(read(d.path()) == Pending::default());
        assert_eq!(
            std::fs::read_dir(d.path()).unwrap().count(),
            0,
            "nothing was created"
        );
        let file = d.path().join(BATCH_DIR);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "not a folder\n").unwrap();
        let lines = sweep_at(d.path(), Some(d.path().join("no-home")), later()).await;
        assert!(lines.is_empty(), "the sweep did not look: {lines:?}");
        assert!(
            read(d.path()) == Pending::default(),
            "the view did not look: {:?}",
            read(d.path())
        );
    }

    #[tokio::test]
    async fn a_failed_sweep_is_one_sweep_line_not_an_error() {
        let t = repo();
        write_as(&t, "dead-1", A, Some("a\n"), 1);
        // A commit hook that refuses makes the commit step fail.
        let hook = t.repo.path().join(".git/hooks/pre-commit");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::write(&hook, "#!/bin/sh\necho nope\nexit 1\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let lines = sweep_at(t.repo.path(), None, later()).await;
        assert!(!lines.is_empty(), "{lines:?}");
        assert!(lines.iter().all(|l| l.starts_with("sweep: ")), "{lines:?}");
        assert!(
            record_file(&t, "dead-1").exists(),
            "the record stays for the next flush"
        );
    }

    /// The project file of a checkout whose write-lock wait is one second, so a call that waits for
    /// the lock fails fast.
    fn short_lock_wait(t: &T) {
        t.write(
            ".codescout/project.toml",
            "[project]\nname = \"t\"\n[security]\nwrite_lock_timeout_secs = 1\n",
        );
    }

    // mutation: call `flush` for every due session, as the first version did; the call then waits
    // for the lock, and its timeout is a `sweep:` line.
    #[tokio::test]
    async fn a_dead_sessions_stuck_chain_takes_no_lock_and_keeps_its_records() {
        let t = repo();
        short_lock_wait(&t);
        write_as(&t, "dead-1", A, Some("a\n"), 1);
        t.write(A, "a, edited by hand\n"); // an unrecorded write: the chain is stuck
        let _lock = crate::cli::write_lock::take_at(
            t.repo.path(),
            Duration::from_secs(1),
            "the test holds the lock",
        )
        .await
        .unwrap();
        let before = commits(&t);
        let lines = sweep_at(t.repo.path(), None, later()).await;
        assert!(lines.is_empty(), "{lines:?}");
        assert_eq!(commits(&t), before);
        assert!(record_file(&t, "dead-1").exists(), "the records stay");
    }

    // mutation: `pending::read` or `pending::sweep_at` passes a no-op readme checker to
    // `verdict_of`; views then miss the stuck entries and `sweep_at` takes the write lock.
    #[tokio::test]
    async fn pending_read_and_sweep_treat_entries_with_untracked_readme_as_stuck() {
        let t = repo();
        short_lock_wait(&t);
        let readme = "docs/boxes/l/l/readme.md";
        let b = "docs/boxes/l/l/b.md";
        t.g(&["rm", "-q", "--cached", readme]);
        t.g(&["commit", "-q", "-m", "untrack collection readme"]);
        write_as(&t, "dead-1", A, Some("a\n"), 1);
        write_as(&t, "dead-1", b, Some("b\n"), 2);

        let view = read(t.repo.path());
        assert_eq!(view.stuck.len(), 2, "{view:?}");
        assert_eq!(view.stuck[0].0, A);
        assert_eq!(view.stuck[1].0, b);
        for (_, why) in &view.stuck {
            assert!(
                why.contains(readme) && why.contains("is not committed; commit it first"),
                "{why}"
            );
        }

        // While the write lock is held, `sweep_at` sees only stuck chains and takes no lock.
        let lock = crate::cli::write_lock::take_at(
            t.repo.path(),
            Duration::from_secs(1),
            "the test holds the lock",
        )
        .await
        .unwrap();
        let before = commits(&t);
        let lines = sweep_at(t.repo.path(), None, later()).await;
        assert!(lines.is_empty(), "{lines:?}");
        assert_eq!(commits(&t), before);
        assert!(record_file(&t, "dead-1").exists(), "the records stay");
        drop(lock);

        // Once the readme is committed, views clear and the dead-session sweep commits both.
        t.g(&["add", "--", readme]);
        t.g(&["commit", "-q", "-m", "commit readme", "--", readme]);
        assert!(read(t.repo.path()).stuck.is_empty());
        let after_readme = commits(&t);
        let lines = sweep_at(t.repo.path(), None, later()).await;
        assert_eq!(commits(&t), after_readme + 1, "{lines:?}");
        assert!(!record_file(&t, "dead-1").exists());
    }

    #[tokio::test]
    async fn a_dead_sessions_held_chain_takes_no_lock_and_keeps_its_records() {
        let t = repo();
        short_lock_wait(&t);
        write_as(&t, "dead-1", A, Some("a\n"), 1);
        t.g(&["update-ref", "refs/holds/dead-1", "HEAD"]);
        let _lock = crate::cli::write_lock::take_at(
            t.repo.path(),
            Duration::from_secs(1),
            "the test holds the lock",
        )
        .await
        .unwrap();
        let lines = sweep_at(t.repo.path(), None, later()).await;
        assert!(lines.is_empty(), "{lines:?}");
        assert!(record_file(&t, "dead-1").exists(), "the records stay");
    }

    #[tokio::test]
    async fn a_session_file_with_only_torn_lines_is_not_due() {
        let t = repo();
        short_lock_wait(&t);
        std::fs::create_dir_all(t.repo.path().join(BATCH_DIR)).unwrap();
        std::fs::write(record_file(&t, "dead-1"), "{not json\n").unwrap();
        let _lock = crate::cli::write_lock::take_at(
            t.repo.path(),
            Duration::from_secs(1),
            "the test holds the lock",
        )
        .await
        .unwrap();
        let lines = sweep_at(t.repo.path(), None, later()).await;
        assert!(lines.is_empty(), "{lines:?}");
    }

    // mutation: ask `liveness` before the file's age in `swept_sessions`; the registry is then read
    // for every session on every call.
    #[test]
    fn the_registry_is_asked_only_about_sessions_whose_file_is_older_than_the_quiet_hour() {
        let t = repo();
        write_as(&t, "young-1", A, Some("a\n"), 1);
        let set = batch::read_records(t.repo.path()).unwrap();
        let asked = std::cell::Cell::new(0);
        let liveness = |_: &str| {
            asked.set(asked.get() + 1);
            super::super::liveness::Liveness::Dead
        };
        let due = swept_sessions(t.repo.path(), &set, &liveness, SystemTime::now()).unwrap();
        assert!(due.is_empty());
        assert_eq!(
            asked.get(),
            0,
            "a young file is not due, whatever the registry says"
        );
        let due = swept_sessions(t.repo.path(), &set, &liveness, later()).unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(asked.get(), 1);
    }

    #[test]
    fn a_sweep_line_goes_last_in_a_text_view_and_into_sweep_in_json() {
        let args = |json| BoxArgs {
            key: None,
            verb: None,
            args: Vec::new(),
            project: None,
            json,
            help: false,
            root_form: false,
        };
        let lines = vec!["sweep: committed 1 entries in l: abc1234".to_string()];
        let mut out = Outcome {
            code: 0,
            stdout: "head: x\n".into(),
        };
        attach(&args(false), &mut out, &lines);
        assert_eq!(
            out.stdout,
            "head: x\nsweep: committed 1 entries in l: abc1234\n"
        );
        let mut out = Outcome {
            code: 0,
            stdout: "{\"shown\":true}\n".into(),
        };
        attach(&args(true), &mut out, &lines);
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["sweep"], json!(lines));
        assert_eq!(v["shown"], true);
        // Not a view: stdout and the code stay as they were.
        let script = BoxArgs {
            key: Some("l".into()),
            verb: Some("mk".into()),
            ..args(false)
        };
        let mut out = Outcome {
            code: 3,
            stdout: "out\n".into(),
        };
        attach(&script, &mut out, &lines);
        assert_eq!((out.code, out.stdout.as_str()), (3, "out\n"));
    }
}
