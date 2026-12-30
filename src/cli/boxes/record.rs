//! What a write of a box does with its files, decided from `(schema.commit, session id, boxCommit
//! veto)`: commit now, print the commit line, or record the write for `codescout box flush`
//! ([`record_or_commit`]). The core writes (`write.rs`) and the script verbs (`run_verb.rs`) both
//! call it, and neither imports the other for it.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use anyhow::Result;

use super::batch::{self, BatchRecord, Blob};
use super::commit::{
    box_commit_vetoed, commit_new_entries, created_paths, new_entry_paths, CommitOutcome, Git,
    VETO_REASON,
};
use super::guard::{BranchGuard, Redo};
use super::liveness::{liveness_of, Liveness};
use super::run_verb::VerbRun;
use crate::librarian::lifecycle::schema::{CollectionSchema, CommitMode};
use crate::librarian::session_registry::{default_profile_dirs, RealProcProbe, SessionRegistry};
use crate::util::text::shell_quote;

/// What a write of a batched box prints in place of the commit line: the commit comes with
/// `codescout box flush`, at the end of the turn.
pub(super) const PENDING: &str = "pending: committed at the end of the turn (codescout box flush)";

/// Whose write it is: the session whose chain a record joins, and the home directory whose
/// `.claude*/sessions` folders say which process owns the session; the call that made it; and the
/// repo-relative paths this call actually wrote (for `call:box` usage attribution).
#[derive(Debug, Clone, Default)]
pub struct Recorder {
    session: Option<String>,
    home: Option<PathBuf>,
    call: Option<Call>,
    written: Arc<parking_lot::Mutex<Vec<String>>>,
}

/// The words of a call after its verb, and whether it read a text on stdin.
#[derive(Debug, Clone)]
struct Call {
    words: Vec<String>,
    read_stdin: Arc<AtomicBool>,
}

/// A stdin that notes whether a byte came from it ([`Recorder::of_call`]).
pub(super) struct Noted<'a> {
    inner: &'a mut dyn std::io::Read,
    read: Arc<AtomicBool>,
}

impl std::io::Read for Noted<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.read.store(true, Ordering::Relaxed);
        }
        Ok(n)
    }
}

impl Recorder {
    pub(super) fn new(session: Option<String>, home: Option<PathBuf>) -> Recorder {
        Recorder {
            session: session.filter(|s| !s.is_empty()),
            home,
            call: None,
            written: Arc::new(parking_lot::Mutex::new(Vec::new())),
        }
    }

    /// Whether [`record_or_commit`] commits a new file of a box with `commit` at once: a batched box
    /// does when no session would flush it.
    pub(super) fn commits_at_once(&self, commit: CommitMode) -> bool {
        match commit {
            CommitMode::NewEntries => true,
            CommitMode::Batched => self.session.is_none(),
            CommitMode::Never => false,
        }
    }

    /// Record a repo-relative path that this call wrote. Normalizes `\` to `/` and strips a
    /// leading `./`, ignores empty, NUL-containing, absolute, Windows-drive, or `../` paths, and
    /// deduplicates while preserving insertion order.
    pub(super) fn note_written(&self, rel: &str) {
        let normalized = rel.replace('\\', "/");
        let trimmed = normalized.strip_prefix("./").unwrap_or(&normalized);
        let bytes = trimmed.as_bytes();
        if trimmed.is_empty()
            || trimmed.contains('\0')
            || trimmed.starts_with('/')
            || trimmed == ".."
            || trimmed.starts_with("../")
            || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
        {
            return;
        }
        let mut written = self.written.lock();
        if !written.iter().any(|p| p == trimmed) {
            written.push(trimmed.to_string());
        }
    }

    /// The repo-relative paths this call recorded as written, in insertion order.
    pub(super) fn written_paths(&self) -> Vec<String> {
        self.written.lock().clone()
    }

    /// Session identifier recorded on this call, if any.
    pub(super) fn session_id(&self) -> Option<&str> {
        self.session.as_deref()
    }

    /// Home directory resolved for session-registry lookups on this call, if any.
    pub(super) fn home(&self) -> Option<&Path> {
        self.home.as_deref()
    }

    /// The same recorder for the call with the words `words` after its verb, and the stdin that
    /// call reads in place of `stdin`.
    pub(super) fn of_call<'a>(
        self,
        words: &[String],
        stdin: &'a mut dyn std::io::Read,
    ) -> (Recorder, Noted<'a>) {
        let read = Arc::new(AtomicBool::new(false));
        let call = Call {
            words: words.to_vec(),
            read_stdin: read.clone(),
        };
        let rec = Recorder {
            call: Some(call),
            ..self
        };
        (rec, Noted { inner: stdin, read })
    }

    /// Whether the call of [`Recorder::of_call`] has read its stdin.
    pub(super) fn has_read_stdin(&self) -> bool {
        self.call
            .as_ref()
            .is_some_and(|c| c.read_stdin.load(Ordering::Relaxed))
    }

    /// What makes the change of this call again: the verb `verb` of the box `key` on the entry
    /// `entry`, typed as `typed`. The line holds the whole call, or there is none: a text from stdin or
    /// from a file, or the file of `--attach`, is not on it.
    pub(super) fn redo(&self, key: &str, verb: &str, typed: &str, entry: &str) -> Redo {
        let elsewhere = |w: &String| {
            w == "-"
                || w.trim_start().starts_with('@')
                || w.starts_with("--text")
                || w.starts_with("--attach")
                || shell_quote(w).is_none()
        };
        let whole = self
            .call
            .as_ref()
            .filter(|c| !c.read_stdin.load(Ordering::Relaxed) && !c.words.iter().any(elsewhere));
        let Some(call) = whole else {
            return Redo::Same {
                key: key.to_string(),
                verb: verb.to_string(),
                entry: entry.to_string(),
            };
        };
        let mut words = call.words.clone();
        if let Some(w) = words.iter_mut().find(|w| *w == typed) {
            *w = entry.to_string();
        }
        words.insert(0, verb.to_string());
        Redo::Line {
            key: key.to_string(),
            words,
        }
    }

    /// The recorder of `session` on this machine.
    pub(super) fn of(session: &super::Session) -> Recorder {
        Recorder::new(session.id.clone(), crate::platform::home_dir())
    }

    /// A write with no session: a batched box commits a new entry at once and records nothing.
    #[cfg(test)]
    pub(super) fn none() -> Recorder {
        Recorder::default()
    }

    /// The pid of the Claude Code process that owns the session, when the registry knows it. A
    /// registry that cannot be read is no pid: it never fails a write.
    fn pid(&self) -> Option<i64> {
        let (sid, home) = (self.session.as_deref()?, self.home.as_deref()?);
        if super::Session::codex_root(sid).is_some() {
            return None;
        }
        let registry = SessionRegistry::load(&default_profile_dirs(home));
        match liveness_of(&registry.resolve(sid, &RealProcProbe)) {
            Liveness::Live { pid } => Some(pid),
            Liveness::Dead | Liveness::Unknown => None,
        }
    }
}

/// Whether the caller of [`record_or_commit`] holds the project write lock already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Lock {
    /// The caller holds it (`add`, `now`, `edit` and `close` take it once for the whole verb).
    Held,
    /// The caller holds none (a script verb runs unlocked, because its own door calls take the
    /// lock): the records are written under it.
    Take,
}

/// The box a write landed in, as [`record_or_commit`] needs it.
pub(super) struct Landing<'a> {
    /// The git root.
    pub root: &'a Path,
    /// The box folder, repo-relative.
    pub dir: &'a str,
    /// The schema read before the write.
    pub schema: &'a CollectionSchema,
    pub key: &'a str,
    /// The verb that wrote: the verb of the record and of the commit message.
    pub verb: &'a str,
    pub rec: &'a Recorder,
    pub lock: Lock,
    /// The drift guard of the command. The caller prints its notes, once for the whole command.
    pub guard: &'a BranchGuard<'a>,
}

/// What a verb wrote.
pub(super) enum Writes<'a> {
    /// New entry files a run created.
    Created(&'a VerbRun),
    /// Entries that existed: each path with the blob it held before the write.
    Changed(&'a [(String, Blob)]),
}

/// What [`record_or_commit`] did.
pub(super) enum Step {
    /// The commit step ran, or declined: the caller words it ([`conclude`]).
    Commit(Result<CommitOutcome>),
    /// The write is recorded: print [`PENDING`].
    Pending,
    /// Nothing is committed or recorded: print the commit line.
    Line,
    /// The write is done and the record is not: why. The caller says it on stderr with the
    /// command that commits the files by hand.
    NotRecorded(String),
}

/// What a write of the box `l` does with its files, decided from `(schema.commit, session id,
/// boxCommit veto)`:
///
/// - not a batched box: new files are committed now (`commit: new-entries`, the step of
///   [`commit_new_entries`]), a changed entry is left to the commit line;
/// - batched and vetoed (`git config codescout.boxCommit false`): nothing is recorded and nothing
///   committed, new files say so as the commit step does, a changed entry gets the commit line;
/// - batched with no session id: new files are committed now as `new-entries` would, a changed
///   entry gets the commit line (nobody would commit it later);
/// - batched with a session id: one record per path ([`batch::record_write`]), under the write
///   lock, with the blob before the write and the blob now. New files are the ones
///   [`commit_refusal`] accepts, all or none, exactly what the commit step would take.
///
/// On a spent branch ([`BranchGuard`]) the commit step and the record are both refused: new files
/// give the refusal, a changed entry asks for the commit line, which is the refusal too.
pub(super) fn record_or_commit(l: &Landing<'_>, writes: Writes<'_>) -> Step {
    match writes {
        Writes::Created(run) => {
            for p in &run.created {
                l.rec.note_written(p);
            }
        }
        Writes::Changed(items) => {
            for (p, _) in items {
                l.rec.note_written(p);
            }
        }
    }
    if l.schema.commit != CommitMode::Batched {
        return match writes {
            Writes::Created(run) => Step::Commit(commit_new_entries(
                l.root, l.guard, l.dir, l.schema, l.key, l.verb, run,
            )),
            Writes::Changed(_) => Step::Line,
        };
    }
    match box_commit_vetoed(&Git::new(l.root)) {
        Ok(false) => {}
        Ok(true) => {
            return match writes {
                Writes::Created(run) => Step::Commit(Ok(CommitOutcome::NotCommitted {
                    reason: VETO_REASON.into(),
                    paths: created_paths(run),
                })),
                Writes::Changed(_) => Step::Line,
            }
        }
        Err(e) => {
            return Step::NotRecorded(format!(
                "git config codescout.boxCommit could not be read: {e:#}"
            ))
        }
    }
    let Some(session) = l.rec.session.as_deref() else {
        return match writes {
            Writes::Created(run) => {
                let mut now = l.schema.clone();
                now.commit = CommitMode::NewEntries;
                Step::Commit(commit_new_entries(
                    l.root, l.guard, l.dir, &now, l.key, l.verb, run,
                ))
            }
            Writes::Changed(_) => Step::Line,
        };
    };
    let created = matches!(writes, Writes::Created(_));
    let items: Vec<(String, Blob)> = match writes {
        Writes::Changed(items) => items.to_vec(),
        Writes::Created(run) => match new_entry_paths(l.root, l.dir, run) {
            Ok(paths) => paths.into_iter().map(|p| (p, Blob::Absent)).collect(),
            Err((reason, paths)) => {
                return Step::Commit(Ok(CommitOutcome::NotCommitted { reason, paths }));
            }
        },
    };
    if items.is_empty() {
        return Step::NotRecorded("no file to record".into());
    }
    if l.guard.refuses() {
        if !created {
            return Step::Line;
        }
        l.guard.wrote(&created_rels(&items));
        return Step::Commit(Ok(CommitOutcome::Failed {
            reason: l.guard.refusal().unwrap_or_default(),
            paths: Vec::new(),
        }));
    }
    match record_all(l, session, &items) {
        Ok(()) => Step::Pending,
        Err(e) => Step::NotRecorded(format!("{e:#}")),
    }
}

fn created_rels(items: &[(String, Blob)]) -> Vec<&str> {
    items.iter().map(|(rel, _)| rel.as_str()).collect()
}

/// One record for each of `items` (a path and the blob it held before the write), with the blob
/// each holds now, under the write lock.
fn record_all(l: &Landing<'_>, session: &str, items: &[(String, Blob)]) -> Result<()> {
    let pid = l.rec.pid();
    let write = || -> Result<()> {
        // Every blob first, then every line in one append: a path that cannot be read leaves no
        // record of the paths before it.
        let mut records = Vec::with_capacity(items.len());
        for (path, pre) in items {
            records.push(BatchRecord {
                box_key: l.key.to_string(),
                path: path.clone(),
                verb: l.verb.to_string(),
                pre: pre.clone(),
                post: batch::blob_of(l.root, path)?,
                session: session.to_string(),
                pid,
                at: batch::record_time(SystemTime::now()),
            });
        }
        batch::record_writes(l.root, &records)
    };
    match l.lock {
        Lock::Held => write(),
        Lock::Take => under_write_lock(l.root, &format!("box {} {}", l.key, l.verb), write),
    }
}

/// Run `f` holding the lock `flush` takes (`take_at` on the git root). The caller is sync and may
/// sit inside a runtime, so the lock is taken on a thread of its own.
fn under_write_lock<T: Send>(
    root: &Path,
    command: &str,
    f: impl FnOnce() -> Result<T> + Send,
) -> Result<T> {
    let config = crate::config::project::ProjectConfig::load_or_default(root)?;
    let timeout = Duration::from_secs(config.security.write_lock_timeout_secs);
    std::thread::scope(|s| {
        s.spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            rt.block_on(async {
                let _lock = crate::cli::write_lock::take_at(root, timeout, command).await?;
                f()
            })
        })
        .join()
        .unwrap_or_else(|_| {
            Err(anyhow::anyhow!(
                "the thread that takes the write lock panicked"
            ))
        })
    })
}

/// The files that a changed entry `rel` leaves in the box: the file with the blob it held before.
/// An entry is archived where it stands (an `archived:` key), so no write moves it.
pub(super) fn changed_files(rel: &str, pre: Blob) -> Vec<(String, Blob)> {
    vec![(rel.to_string(), pre)]
}

/// Say on `notes` that the write is done and its record is not, with the line that commits each of
/// `paths` by hand, or with the refusal of `guard`.
pub(super) fn say_not_recorded(
    notes: &mut dyn Write,
    guard: &BranchGuard<'_>,
    key: &str,
    verb: &str,
    why: &str,
    paths: &[String],
) {
    let _ = writeln!(notes, "not recorded: {why}");
    if !paths.is_empty() && guard.refuses() {
        guard.wrote(paths);
        let why = guard.refusal().unwrap_or_default();
        let _ = writeln!(notes, "no commit line: {why}");
        return;
    }
    for rel in paths {
        let name = rel.rsplit('/').next().unwrap_or(rel);
        let entry = name.strip_suffix(".md").unwrap_or(name);
        match commit_line(key, verb, entry, &[rel.as_str()]) {
            Ok(line) => {
                let line = commit_line_here(&line, guard.root());
                let _ = writeln!(notes, "commit by hand: {line}");
            }
            Err(why) => {
                let _ = writeln!(notes, "no commit line for {rel}: {why}");
            }
        }
    }
}

/// The line that commits what a verb wrote, as one line: `git add -- <path>... && git commit -m
/// <message> -- <path>...`. The `add` is for a file git does not track yet (a box whose readme does
/// not say `commit: new-entries` leaves its entries untracked), and the pathspec after `--` commits
/// those files alone, whatever else is staged. `rels` lists every file the verb wrote, the new
/// entry first (`supersede` writes the new decision and each old one it closes, and commits none
/// of them); the other verbs write one. The verb prints the line and runs none of it. The message
/// and the paths hold user text (the key of the box, the file stem of the entry), so each goes
/// through [`shell_quote`], which single-quotes a word that has a character outside
/// `[A-Za-z0-9_@%+=:,./-]`; a text that cannot be one shell word on one line (a line break, a
/// carriage return, a NUL) gives the reason there is no line.
///
/// Each path is a pathspec as git reads it: a file name with a glob character (`*`, `?`, `[` or a
/// backslash) also matches the files the pattern names, as measured with `git add -- 'e[x].md'`,
/// which stages `ex.md` too. An entry key is a slug (`^[a-z0-9]+(-[a-z0-9]+)*$`), so the file
/// of an entry made by a verb holds none; a path with one gives the reason there is no line, and the
/// file named by hand is committed by hand. The line stays the plain form because the repository's own commit guards read it as typed:
/// `scripts/post-index-change-stage-log.sh` compares the paths of the `git add` command line with the
/// staged path as strings, so a `:(literal)` prefix leaves the staged path with no owner, and the
/// guard then refuses the commit; and `GIT_LITERAL_PATHSPECS=1` in front of `git commit` reaches the
/// hooks, where `pre-commit-orphaned-citations.sh` greps files with the glob `-- '*.md'` and
/// finds none.
pub(super) fn commit_line(
    key: &str,
    verb: &str,
    entry: &str,
    rels: &[&str],
) -> Result<String, String> {
    let quoted = |what: &str, text: &str| {
        shell_quote(text).ok_or_else(|| {
            format!("the {what} holds a line break, a carriage return or a NUL, which no one-line command can carry; commit the entry by hand")
        })
    };
    let message = quoted(
        "box key or entry key",
        &format!("docs(trackers): {key}: {verb} {entry}"),
    )?;
    let paths = rels
        .iter()
        .map(|rel| quoted("path of the entry", rel))
        .collect::<Result<Vec<_>, _>>()?
        .join(" ");
    if let Some(rel) = rels.iter().find(|rel| rel.contains(['*', '?', '[', '\\'])) {
        return Err(format!(
            "the path {rel} holds a glob character (`*`, `?`, `[` or `\\`), which git reads as a pattern, so the line would also stage and commit the files that pattern matches; commit the entry by hand"
        ));
    }
    Ok(format!(
        "git add -- {paths} && git commit -m {message} -- {paths}"
    ))
}

/// `stdout` with every [`commit_line`] in it made runnable from `cwd`. The paths of a line are
/// relative to the git root `root`, and git reads a pathspec from the directory it runs in, so a
/// call made from a linked worktree (`--project <main>`) or from a subdirectory prints a line that
/// fails there. From the root nothing changes; elsewhere both `git` words of the line gain
/// `-C <root>`, as the lines of `box new` already do. `json` escapes the root for a JSON string.
pub(super) fn commit_line_from(stdout: &str, root: &Path, cwd: &Path, json: bool) -> String {
    if super::new::is_at_root(root, cwd) {
        return stdout.to_string();
    }
    let mut git = format!("git -C {}", super::new::quoted_root(root));
    if json {
        git = serde_json::to_string(&git).map_or(git, |s| s[1..s.len() - 1].to_string());
    }
    stdout
        .replace("git add -- ", &format!("{git} add -- "))
        .replace("git ls-files ", &format!("{git} ls-files "))
        .replace(" && git commit -m ", &format!(" && {git} commit -m "))
}

/// [`commit_line_from`] for a line that does not go through the answer on stdout, where the caller's
/// directory is applied once: a note on stderr, and the reason of a stuck entry. The directory is
/// that of the process, as for the remedy of [`BranchGuard`].
pub(super) fn commit_line_here(text: &str, root: &Path) -> String {
    let cwd = std::env::current_dir().unwrap_or_default();
    commit_line_from(text, root, &cwd, false)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::librarian::session_registry::ProcProbe;

    // mutation: `commit_line_from` rewrites nothing, rewrites only the first `git`, or rewrites at the root.
    #[test]
    fn a_commit_line_run_away_from_the_root_names_the_root_in_both_git_words() {
        let root = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(root.path()).unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let line = commit_line("k", "close", "e", &["docs/k/e.md"]).unwrap();
        let out = format!("e\n{line}\ngit ls-files -z -dmo -- docs/k | xargs -0 git add -- && git commit -m 'm' -- docs/k\n");
        assert_eq!(commit_line_from(&out, &root, &root, false), out);
        let moved = commit_line_from(&out, &root, elsewhere.path(), false);
        let git = format!("git -C {}", super::super::new::quoted_root(&root));
        assert_eq!(
            moved,
            format!(
                "e\n{git} add -- docs/k/e.md && {git} commit -m 'docs(trackers): k: close e' -- docs/k/e.md\n{git} ls-files -z -dmo -- docs/k | xargs -0 {git} add -- && {git} commit -m 'm' -- docs/k\n"
            )
        );
    }

    // mutation: `pid` reads no registry, or maps `Live` to `None`.
    #[test]
    fn a_live_session_of_the_registry_gives_its_pid_and_any_other_gives_none() {
        let home = tempfile::tempdir().unwrap();
        let sessions = home.path().join(".claude/sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        // The registry row of this very process: its socket exists and its start time matches.
        let socket = home.path().join("messaging.sock");
        let _listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let pid = i64::from(std::process::id());
        let start = RealProcProbe.starttime(pid).expect("/proc/<pid>/stat");
        std::fs::write(
            sessions.join(format!("{pid}.json")),
            serde_json::json!({
                "pid": pid, "sessionId": "sid-live", "cwd": "/r",
                "procStart": start, "messagingSocketPath": socket,
            })
            .to_string(),
        )
        .unwrap();
        let rec = |sid: &str| Recorder::new(Some(sid.into()), Some(home.path().to_path_buf()));
        assert_eq!(rec("sid-live").pid(), Some(pid));
        assert_eq!(rec("sid-unknown").pid(), None);
        // No home, no session: no pid, and no failure.
        assert_eq!(Recorder::new(Some("sid-live".into()), None).pid(), None);
        assert_eq!(Recorder::new(None, Some(home.path().into())).pid(), None);
    }
    // mutation: `record_all` appends each record as its blob is computed, not all after the last.
    #[test]
    fn a_two_path_write_whose_second_blob_cannot_be_computed_leaves_no_record() {
        use crate::cli::boxes::commit::tests::{readme_line, repo_with_readme};
        use crate::librarian::lifecycle::collection::load_collection;
        let t = repo_with_readme(&readme_line("commit: batched\n"));
        let root = t.repo.path();
        let (a, b) = ("docs/boxes/l/l/a.md", "docs/boxes/l/l/b.md");
        t.write(a, "a\n");
        // A symbolic link has no blob: the second path fails.
        std::os::unix::fs::symlink("a.md", root.join(b)).unwrap();
        let schema = load_collection(root, "l").unwrap().tree.collections[0]
            .schema
            .clone();
        let rec = Recorder::new(None, None);
        let landing = Landing {
            root,
            dir: "docs/boxes/l/l",
            schema: &schema,
            key: "l",
            verb: "close",
            rec: &rec,
            lock: Lock::Held,
            guard: &BranchGuard::new(root),
        };
        let items = vec![(a.to_string(), Blob::Absent), (b.to_string(), Blob::Absent)];
        let err = record_all(&landing, "s-two", &items).unwrap_err();
        assert!(format!("{err:#}").contains("symbolic link"), "{err:#}");
        let set = batch::read_records(root).unwrap();
        assert!(
            set.by_session.values().all(|v| v.is_empty()),
            "no record of the first path: {set:?}"
        );
        // With both readable, both are recorded.
        std::fs::remove_file(root.join(b)).unwrap();
        t.write(b, "b\n");
        record_all(&landing, "s-two", &items).unwrap();
        assert_eq!(
            batch::read_records(root).unwrap().by_session["s-two"].len(),
            2
        );
    }

    #[test]
    fn note_written_normalizes_deduplicates_and_ignores_non_repo_paths() {
        let rec = Recorder::new(None, None);
        rec.note_written("docs\\boxes\\q\\a.md");
        rec.note_written("./docs/boxes/q/a.md");
        rec.note_written("docs/boxes/q/b.md");
        for ignored in [
            "",
            "/abs/path.md",
            "../outside.md",
            "..",
            "C:\\abs\\path.md",
            "docs/bad\0name.md",
        ] {
            rec.note_written(ignored);
        }
        let cloned = rec.clone();
        cloned.note_written("docs/boxes/q/c.md");
        assert_eq!(
            rec.written_paths(),
            vec![
                "docs/boxes/q/a.md",
                "docs/boxes/q/b.md",
                "docs/boxes/q/c.md",
            ]
        );
        let mut empty = std::io::empty();
        let (sub, _) = rec.of_call(&[], &mut empty);
        sub.note_written("docs/boxes/q/d.md");
        assert_eq!(
            cloned.written_paths(),
            vec![
                "docs/boxes/q/a.md",
                "docs/boxes/q/b.md",
                "docs/boxes/q/c.md",
                "docs/boxes/q/d.md",
            ]
        );
    }
}
