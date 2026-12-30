//! Batch records: what a write to a box in `commit: batched` mode leaves behind until a flush
//! commits it.
//!
//! Each session appends one JSON line per write to `<root>/.codescout/box/state/batched/<session>.jsonl`:
//! the path, and the git blob the file held before the write (`pre`) and after it (`post`). The
//! records of one path, from every session and ordered by time, form a chain. [`judge`] reads a
//! chain against the blob HEAD holds and the blob the working file holds, and says whether a flush
//! may commit the path, whether someone already committed it, or why it is stuck.
//!
//! No function here takes a lock: the caller holds the write lock of the box. `at` is written by
//! [`record_time`] in one fixed-width UTC shape, and [`record_write`] refuses any other, so ordering
//! by `at` is ordering as a string.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::time::SystemTime;

use super::run_verb::make_state_dir;

/// The folder of the session files, relative to the root of the repository.
pub const BATCH_DIR: &str = ".codescout/box/state/batched";

/// The git blob a file holds, or that it does not exist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum Blob {
    Absent,
    Id(String),
}

impl From<Blob> for String {
    fn from(b: Blob) -> String {
        match b {
            Blob::Absent => "absent".to_string(),
            Blob::Id(id) => id,
        }
    }
}

impl TryFrom<String> for Blob {
    type Error = String;

    fn try_from(s: String) -> std::result::Result<Blob, String> {
        if s == "absent" {
            Ok(Blob::Absent)
        } else if !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit()) {
            Ok(Blob::Id(s))
        } else {
            Err(format!("`{s}` is neither `absent` nor a hex object id"))
        }
    }
}

/// One write to one path: the blob before it and the blob after it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchRecord {
    #[serde(rename = "box")]
    pub box_key: String,
    pub path: String,
    pub verb: String,
    pub pre: Blob,
    pub post: Blob,
    pub session: String,
    pub pid: Option<i64>,
    pub at: String,
}

/// The time of a record: UTC with microseconds and a trailing `Z`, always 27 characters, for
/// example `2026-11-22T06:25:25.123456Z`. Strings of this shape sort in time order.
pub fn record_time(now: SystemTime) -> String {
    chrono::DateTime::<chrono::Utc>::from(now)
        .format("%Y-%m-%dT%H:%M:%S%.6fZ")
        .to_string()
}

/// Whether `at` has the shape [`record_time`] writes: `YYYY-MM-DDTHH:MM:SS.ffffffZ`.
fn is_record_time(at: &str) -> bool {
    let b = at.as_bytes();
    b.len() == 27
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            19 => *c == b'.',
            26 => *c == b'Z',
            _ => c.is_ascii_digit(),
        })
}

/// A path of the repository: relative, with no `..` component.
fn check_rel(rel: &str) -> Result<()> {
    let p = Path::new(rel);
    if p.is_absolute() || p.components().any(|c| c == std::path::Component::ParentDir) {
        bail!("{rel} is not a path inside the repository: it is absolute or has a `..` component");
    }
    Ok(())
}

/// A `git` process in `root`, free of the variables a hook sets for another repository.
pub(super) fn git(root: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(root);
    for var in crate::util::git_env::GIT_REDIRECTING_ENV {
        c.env_remove(var);
    }
    c
}

/// The blob of the working file `rel` (relative to `root`), written to the object store. A file
/// that does not exist is `Absent`; a symbolic link or anything that is not a regular file is an
/// error, as is any other failure to read it.
pub fn blob_of(root: &Path, rel: &str) -> Result<Blob> {
    blob_with(root, rel, true)
}

/// [`blob_of`] without the write: the id the working file would have, for a caller that only
/// compares (a judge, a view). The object store is left as it was.
pub fn blob_read(root: &Path, rel: &str) -> Result<Blob> {
    blob_with(root, rel, false)
}

fn blob_with(root: &Path, rel: &str, write: bool) -> Result<Blob> {
    check_rel(rel)?;
    let full = root.join(rel);
    let meta = match std::fs::symlink_metadata(&full) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Blob::Absent),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", full.display())),
    };
    if meta.file_type().is_symlink() {
        bail!("{rel} is a symbolic link; a batched box holds regular files");
    }
    if !meta.is_file() {
        bail!("{rel} is not a regular file");
    }
    let mut cmd = git(root);
    cmd.arg("hash-object");
    if write {
        cmd.arg("-w");
    }
    let out = cmd
        .args(["--", rel])
        .output()
        .context("cannot run git hash-object")?;
    if !out.status.success() {
        bail!(
            "git hash-object {rel} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(Blob::Id(
        String::from_utf8_lossy(&out.stdout).trim().to_string(),
    ))
}

/// The blob `base` holds at `rel`, relative to `root`; `Absent` when that commit holds nothing
/// there. `base` must resolve to a commit: a name that is not one, or a repository with no commit
/// yet, is an error and not `Absent`. Any other failure is an error too.
pub fn head_blob(root: &Path, base: &str, rel: &str) -> Result<Blob> {
    check_rel(rel)?;
    let commit = format!("{base}^{{commit}}");
    let out = git(root)
        .args(["rev-parse", "--verify", "--quiet", &commit])
        .output()
        .context("cannot run git rev-parse")?;
    if !out.status.success() {
        bail!(
            "`{base}` is not a commit in this repository {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let spec = format!("{base}:./{rel}");
    let out = git(root)
        .args(["rev-parse", "--verify", "--quiet", &spec])
        .output()
        .context("cannot run git rev-parse")?;
    match out.status.code() {
        Some(0) => Ok(Blob::Id(
            String::from_utf8_lossy(&out.stdout).trim().to_string(),
        )),
        // `--quiet` makes "no such object" exit 1 with no message; anything else is a failure.
        Some(1) if out.stderr.is_empty() => Ok(Blob::Absent),
        _ => bail!(
            "git rev-parse {spec} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ),
    }
}

/// Whether `session` can name a file of the state folders: not empty, not `.` or `..`, and with no
/// path separator or NUL. The one rule for every per-session file (`<session>.jsonl`,
/// `<session>.last`, the baseline of `changes`).
pub(super) fn valid_session_name(session: &str) -> Result<()> {
    if session.is_empty()
        || session == "."
        || session == ".."
        || session.contains(['/', '\\', '\0'])
    {
        bail!("`{session}` is not usable as a session file name");
    }
    Ok(())
}

fn session_file_name(session: &str) -> Result<String> {
    valid_session_name(session)?;
    Ok(format!("{session}.jsonl"))
}

/// Append `rec` as one line to the file of its session, making the folder (with a `.gitignore` of
/// `*`) on first use. A file whose last line was cut short gets a newline first, so the new record
/// does not join the torn text.
pub fn record_write(root: &Path, rec: &BatchRecord) -> Result<()> {
    record_writes(root, std::slice::from_ref(rec))
}

/// Append every record of `recs` (all of one session) in one write, so a failure leaves none of
/// them, as [`record_write`] does for one. Nothing is written when any record is not valid.
pub fn record_writes(root: &Path, recs: &[BatchRecord]) -> Result<()> {
    let Some(first) = recs.first() else {
        return Ok(());
    };
    let dir = root.join(BATCH_DIR);
    make_state_dir(&dir)?;
    let file = dir.join(session_file_name(&first.session)?);
    let mut text = String::new();
    for rec in recs {
        if rec.session != first.session {
            bail!("a batch of records holds the records of one session");
        }
        if !is_record_time(&rec.at) {
            bail!(
                "`{}` is not a record time; use record_time (YYYY-MM-DDTHH:MM:SS.ffffffZ)",
                rec.at
            );
        }
        text.push_str(&serde_json::to_string(rec).context("cannot serialise a batch record")?);
        text.push('\n');
    }
    let needs_break = match std::fs::read(&file) {
        Ok(bytes) => bytes.last().is_some_and(|b| *b != b'\n'),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", file.display())),
    };
    if needs_break {
        text.insert(0, '\n');
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
        .with_context(|| format!("cannot open {}", file.display()))?;
    f.write_all(text.as_bytes())
        .with_context(|| format!("cannot append to {}", file.display()))
}
/// The last flush of a session that did not end clean, kept beside its records as
/// `<session>.last`, so a view can say why the records still wait.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastOutcome {
    /// `failed` (the commit step did not commit) or `stands` (a commit exists and needs a hand).
    pub kind: String,
    pub reason: String,
    /// A record time ([`record_time`]).
    pub at: String,
}

fn last_path(root: &Path, session: &str) -> Result<PathBuf> {
    session_file_name(session)?;
    Ok(root.join(BATCH_DIR).join(format!("{session}.last")))
}

/// Keep the outcome of a flush that did not end clean for `session`, replacing an earlier one.
pub fn write_last(root: &Path, session: &str, kind: &str, reason: &str) -> Result<()> {
    let file = last_path(root, session)?;
    make_state_dir(&root.join(BATCH_DIR))?;
    let last = LastOutcome {
        kind: kind.to_string(),
        reason: reason.to_string(),
        at: record_time(SystemTime::now()),
    };
    let text = serde_json::to_string(&last).context("cannot serialise a flush outcome")?;
    crate::util::fs::atomic_write(&file, &format!("{text}\n"))
        .with_context(|| format!("cannot write {}", file.display()))
}

/// Delete each kept outcome whose session file is gone (removed by hand, as the torn-line exit
/// says): it says why records wait, and none wait. A file that cannot be deleted is left; the
/// next flush tries again.
pub fn drop_orphan_last(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root.join(BATCH_DIR)) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(sid) = name.strip_suffix(".last") else {
            continue;
        };
        let has_file =
            session_file_name(sid).is_ok_and(|file| root.join(BATCH_DIR).join(file).is_file());
        if !has_file {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Forget the outcome kept for `session`; none kept is no error.
pub fn clear_last(root: &Path, session: &str) -> Result<()> {
    let file = last_path(root, session)?;
    match std::fs::remove_file(&file) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).with_context(|| format!("cannot delete {}", file.display())),
    }
}

/// The outcome kept for each session, by session id. A file that does not parse is skipped, and a
/// folder that does not exist keeps none.
pub fn read_last(root: &Path) -> BTreeMap<String, LastOutcome> {
    let mut out = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(root.join(BATCH_DIR)) else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(sid) = name.strip_suffix(".last") else {
            continue;
        };
        let parsed = std::fs::read_to_string(entry.path())
            .ok()
            .and_then(|t| serde_json::from_str::<LastOutcome>(&t).ok());
        if let Some(last) = parsed {
            out.insert(sid.to_string(), last);
        }
    }
    out
}

/// Every record on disk, by session, and the lines that did not parse.
#[derive(Debug, Default)]
pub struct RecordSet {
    /// Records of each session in file order; the key is the file stem.
    pub by_session: BTreeMap<String, Vec<BatchRecord>>,
    /// `(file name, 1-based line)` of each line that is not a record. Blank lines are not listed.
    pub torn: Vec<(String, usize)>,
}

enum Line {
    Record(BatchRecord),
    /// The text of a line that does not parse.
    Torn(String),
}

/// The `.jsonl` files of the folder as `(file name, path)`, sorted by name; none when the folder
/// does not exist.
fn session_files(root: &Path) -> Result<Vec<(String, PathBuf)>> {
    let dir = root.join(BATCH_DIR);
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", dir.display())),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.with_context(|| format!("cannot read {}", dir.display()))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".jsonl") && path.is_file() {
            files.push((name, path));
        }
    }
    files.sort();
    Ok(files)
}

/// The non-blank lines of a session file with their 1-based numbers.
fn read_lines(path: &Path) -> Result<Vec<(usize, Line)>> {
    let bytes = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| match serde_json::from_str::<BatchRecord>(l) {
            Ok(r) => (i + 1, Line::Record(r)),
            Err(_) => (i + 1, Line::Torn(l.to_string())),
        })
        .collect())
}

/// Read every session file. A line that does not parse is listed in `torn` and skipped.
pub fn read_records(root: &Path) -> Result<RecordSet> {
    let mut set = RecordSet::default();
    for (name, path) in session_files(root)? {
        let stem = name.trim_end_matches(".jsonl").to_string();
        let records = set.by_session.entry(stem).or_default();
        for (n, line) in read_lines(&path)? {
            match line {
                Line::Record(r) => records.push(r),
                Line::Torn(_) => set.torn.push((name.clone(), n)),
            }
        }
    }
    Ok(set)
}

/// The records of one path, from every session, in the order they were written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chain {
    pub path: String,
    pub records: Vec<BatchRecord>,
}

impl Chain {
    /// The records after the last point of the chain that `head` is: none when `head` is the last
    /// `post`, else the records from the last one whose `pre` it is. `None` when `head` is no such
    /// point. A flush commits the change from `HEAD` to the last `post`, so only these records must
    /// explain it: what came before is in `HEAD` (a hand commit keeps the records) or gone (a
    /// restore), and so is a write there that no record names.
    pub fn since(&self, head: &Blob) -> Option<&[BatchRecord]> {
        if self.records.last().is_some_and(|r| r.post == *head) {
            return Some(&[]);
        }
        let from = self.records.iter().rposition(|r| r.pre == *head)?;
        Some(&self.records[from..])
    }
}

/// One chain per path, in path order; the records of a chain are ordered by `at`, and records with
/// the same `at` keep their order (sessions by name, then file order).
pub fn chains(set: &RecordSet) -> Vec<Chain> {
    let mut by_path: BTreeMap<String, Vec<BatchRecord>> = BTreeMap::new();
    for records in set.by_session.values() {
        for r in records {
            by_path.entry(r.path.clone()).or_default().push(r.clone());
        }
    }
    by_path
        .into_iter()
        .map(|(path, mut records)| {
            records.sort_by(|a, b| a.at.cmp(&b.at));
            Chain { path, records }
        })
        .collect()
}

/// What a flush does with one chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The records lead from the blob HEAD holds to the working file with no gap: commit it.
    Eligible,
    /// The working file equals HEAD; nothing to commit.
    Done,
    /// A flush must not touch it; the text says what differs.
    Stuck(String),
}

/// Judge `chain` against the blob HEAD holds (`head`) and the blob of the working file (`work`).
/// `held` says whether a session holds a publish hold.
///
/// A working file that equals HEAD is `Done` first, whatever else is true of the chain: there is
/// nothing to commit and nothing a hold could publish. Otherwise the checks run in this order and
/// the `Stuck` text names the first that fails: a held session; a link that does not match between
/// two of the records after HEAD ([`Chain::since`]; of all records when HEAD is no point of the
/// chain); HEAD being no point of the chain; the working file differing from the last `post`. So the
/// diff of an eligible chain is recorded writes and nothing else. Every `Stuck` chain has a working
/// file that differs from HEAD, so committing the path by hand turns it into `Done`.
///
/// The commands of the text run in the git root, which the paths of a chain are relative to. For a
/// reader who may stand elsewhere the judge is [`judge_away`].
pub fn judge(chain: &Chain, head: &Blob, work: &Blob, held: &dyn Fn(&str) -> bool) -> Verdict {
    judge_away(chain, head, work, held, None)
}

/// [`judge`] for the reader of its text: `away` is the git root when the reader does not stand in it
/// ([`away_from`]), and each command of the text then names it.
pub(super) fn judge_away(
    chain: &Chain,
    head: &Blob,
    work: &Blob,
    held: &dyn Fn(&str) -> bool,
    away: Option<&Path>,
) -> Verdict {
    let Some(last) = chain.records.last() else {
        return Verdict::Stuck("the chain has no records".to_string());
    };
    if work == head {
        return Verdict::Done;
    }
    let path = &chain.path;
    if let Some(r) = chain.records.iter().find(|r| held(&r.session)) {
        let sid = super::Session::short_label(&r.session);
        return Verdict::Stuck(format!(
            "the hold of session {sid} keeps {path}; it commits after \
                 `scripts/hold-publish.sh release`, and no other session may commit it"
        ));
    }
    let since = chain.since(head);
    // The diff starts at the last blob the records explain. When HEAD is no point of the chain, a write
    // before the first record or a commit is unexplained too, so it starts at what HEAD holds.
    let advice = |known| read_then_commit(path, since.map_or(head, |_| known), work, away);
    for pair in since.unwrap_or(&chain.records).windows(2) {
        if pair[1].pre != pair[0].post {
            return Verdict::Stuck(format!(
                "a record's pre does not match the previous post, so a write to {path} is \
                 missing from the records{}",
                advice(&pair[0].post)
            ));
        }
    }
    if since.is_none() {
        let what = match head {
            Blob::Id(_) => format!("HEAD holds a version of {path} this chain did not start from"),
            Blob::Absent => {
                format!("HEAD does not hold {path}, but this chain started from a version of it")
            }
        };
        return Verdict::Stuck(format!("{what}{}", advice(head)));
    }
    if *work != last.post {
        let what = match (work, &last.post) {
            // The shell opens the file after `>`, so `-C` does not reach it: away from the root it
            // is the absolute path.
            (Blob::Absent, Blob::Id(post)) => format!(
                "the file was deleted after its last record (`{} cat-file -p {post} > {}` restores it)",
                git_word(away),
                super::new::quoted_root(&away.map_or_else(|| path.into(), |root| root.join(path)))
            ),
            _ => "the working file changed after its last record".to_string(),
        };
        return Verdict::Stuck(format!("{what}{}", advice(&last.post)));
    }
    Verdict::Eligible
}

/// `root` when the process does not stand in it, else `None`: the `away` of [`judge_away`].
pub(super) fn away_from(root: &Path) -> Option<&Path> {
    let at_root = std::env::current_dir().is_ok_and(|cwd| super::new::is_at_root(root, &cwd));
    (!at_root).then_some(root)
}

/// The start of each git command of a reason: `git`, or `git -C <root>` when the reader is `away`.
fn git_word(away: Option<&Path>) -> String {
    away.map_or_else(
        || "git".to_string(),
        |root| format!("git -C {}", super::new::quoted_root(root)),
    )
}

/// The one line that commits `path` alone: `git add -- <path> && git commit -m <message> -- <path>`,
/// or the `git commit` alone for a file that is `gone`: `git add` fails when the deletion is staged.
fn commit_by_hand(path: &str, gone: bool, away: Option<&Path>) -> String {
    let git = git_word(away);
    let file = super::promote::quoted(path);
    let message = super::promote::quoted(&format!("docs: {path}"));
    let commit = format!("{git} commit -m {message} -- {file}");
    match gone {
        true => commit,
        false => format!("{git} add -- {file} && {commit}"),
    }
}

/// Where the advice of [`read_then_commit`] starts in a reason: up to the word `git` of its diff,
/// which `-C <root>` may follow.
const READ_GIT: &str = "; read `git";
/// What stands between that word, with its `-C <root>`, and where the diff starts.
const DIFF: &str = " diff ";
/// What stands between its diff and its hand commit.
const THEN_COMMIT: &str = ", then commit the path by hand to settle it: ";

/// The way out of a stuck chain, to follow what is wrong: the working file may hold a write the
/// records do not explain (a peer's), so the diff is read before the hand commit. The diff starts
/// where [`diff_start`] says.
fn read_then_commit(path: &str, known: &Blob, work: &Blob, away: Option<&Path>) -> String {
    let git = git_word(away);
    let file = super::promote::quoted(path);
    let start = diff_start(known, work);
    let commit = commit_by_hand(path, *work == Blob::Absent, away);
    format!("; read `{git}{DIFF}{start}-- {file}`{THEN_COMMIT}{commit}")
}

/// What `git diff` must compare the working file with to show the unexplained write, with a space
/// after it: the blob `known`, or nothing (the whole file) when that is `Absent`. A plain `git diff`
/// compares with the index, so it is empty for a new entry and for a staged edit. A file that is gone
/// is compared with HEAD: `git diff <blob>` of it is an error.
fn diff_start(known: &Blob, work: &Blob) -> String {
    match (known, work) {
        (_, Blob::Absent) => "HEAD ".to_string(),
        (Blob::Id(blob), _) => format!("{blob} "),
        (Blob::Absent, _) => "--no-index /dev/null ".to_string(),
    }
}

/// The diff of [`read_then_commit`] for a line that names the path already: `git` is its first words,
/// `start` is as [`diff_start`] writes it, and a blob is cut to 12 digits.
fn short_diff(git: &str, start: &str) -> String {
    match start.trim_end() {
        flags if flags.starts_with('-') => format!("its `{git}{DIFF}{flags}`"),
        blob => format!("its `{git}{DIFF}{}`", blob.get(..12).unwrap_or(blob)),
    }
}

/// `why` as `(what is wrong, the ` -C <root>` of its diff or nothing, where the diff starts, what
/// follows the diff)` when it holds the diff of [`read_then_commit`]. The root is free text, so the
/// last [`DIFF`] in front of the path ends it: no start of a diff holds one.
fn cut_at_diff<'w>(why: &'w str, path: &str) -> Option<(&'w str, &'w str, &'w str, &'w str)> {
    let (what, rest) = why.rsplit_once(READ_GIT)?;
    let (diff, after) = rest.split_once(&format!("-- {}`", super::promote::quoted(path)))?;
    let (away, start) = diff.rsplit_once(DIFF)?;
    Some((what, away, start, after))
}

/// `why` as `(what is wrong, the short diff, the hand commit)` when it ends with the advice of
/// [`read_then_commit`], for a view that has no room for the whole reason.
pub(super) fn split_advice<'w>(why: &'w str, path: &str) -> Option<(&'w str, String, &'w str)> {
    let (what, away, start, after) = cut_at_diff(why, path)?;
    let commit = after.strip_prefix(THEN_COMMIT)?;
    Some((what, short_diff(&format!("git{away}"), start), commit))
}

/// `why` with its `git diff` command in the short form, for a line that names the path already. The
/// line is clipped at its end, so the form leaves out `-C <root>` too: a long root would push off the
/// cause that follows the diff. The whole command is in `--json`.
pub(super) fn with_short_diff(why: &str, path: &str) -> String {
    cut_at_diff(why, path)
        .map(|(what, _, start, after)| format!("{what}; read {}{after}", short_diff("git", start)))
        .unwrap_or_else(|| why.to_string())
}

/// `why` with the last commit of `path` named in it, in front of the `git diff` the reason sends the
/// caller to read: the caller cannot tell from a diff whose commit made HEAD differ from the records
/// (a hand commit, a scrub, a peer's). For a chain that HEAD is no point of ([`Chain::since`]) only:
/// else the records explain the commit, and naming it blames it for the unrecorded write. A reason
/// with no diff (a hold's) stays as it is, and `last` is not asked. [`judge`] is pure and cannot ask
/// git, so the caller asks.
pub(super) fn naming_last_commit(
    why: String,
    path: &str,
    last: impl FnOnce() -> Option<String>,
) -> String {
    let Some(at) = why.find(READ_GIT) else {
        return why;
    };
    match last() {
        Some(commit) => format!(
            "{}; the last commit of {path} is {commit}{}",
            &why[..at],
            &why[at..]
        ),
        None => why,
    }
}

/// The last commit of `path` reachable from `base`, as `<short id> <date> <subject>` (the line cut at 72
/// characters), or `None` when the path has no commit there or git fails.
pub(super) fn last_commit(root: &Path, base: &str, path: &str) -> Option<String> {
    let out = git(root)
        .args(["log", "-1", "--format=%h %cs %s", base, "--", path])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if line.is_empty() {
        return None;
    }
    Some(match line.char_indices().nth(72) {
        Some((cut, _)) => format!("{}…", line[..cut].trim_end()),
        None => line,
    })
}

/// Rewrite each session file without the records of `paths`; a file left with no record is
/// deleted, and its torn lines with it (the flush that reads them has named them already). In a
/// file that keeps a record, a line that does not parse stays. A file with no record of `paths` is
/// not touched.
pub fn remove_paths(root: &Path, paths: &BTreeSet<String>) -> Result<()> {
    for (_, file) in session_files(root)? {
        let lines = read_lines(&file)?;
        let removed = lines
            .iter()
            .filter(|(_, l)| matches!(l, Line::Record(r) if paths.contains(&r.path)))
            .count();
        if removed == 0 {
            continue;
        }
        let records_left = lines
            .iter()
            .filter(|(_, l)| matches!(l, Line::Record(_)))
            .count()
            - removed;
        let kept: Vec<String> = lines
            .into_iter()
            .filter_map(|(_, line)| match line {
                Line::Record(r) if paths.contains(&r.path) => None,
                Line::Record(r) => Some(serde_json::to_string(&r)),
                Line::Torn(text) => Some(Ok(text)),
            })
            .collect::<std::result::Result<_, _>>()
            .context("cannot serialise a batch record")?;
        if records_left == 0 {
            std::fs::remove_file(&file)
                .with_context(|| format!("cannot delete {}", file.display()))?;
            // The outcome kept for the session goes with its file.
            if let Some(sid) = file
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_suffix(".jsonl"))
            {
                clear_last(root, sid)?;
            }
        } else {
            let mut text = kept.join("\n");
            text.push('\n');
            crate::util::fs::atomic_write(&file, &text)
                .with_context(|| format!("cannot rewrite {}", file.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(s: &str) -> Blob {
        Blob::Id(s.to_string())
    }

    fn rec(path: &str, pre: Blob, post: Blob, session: &str, at: &str) -> BatchRecord {
        BatchRecord {
            box_key: "bugs".into(),
            path: path.into(),
            verb: "new".into(),
            pre,
            post,
            session: session.into(),
            pid: Some(42),
            at: at.into(),
        }
    }

    fn chain(records: Vec<BatchRecord>) -> Chain {
        Chain {
            path: records[0].path.clone(),
            records,
        }
    }

    /// A valid record time `n` seconds past a fixed minute.
    fn at(n: u64) -> String {
        record_time(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + n))
    }

    fn never(_: &str) -> bool {
        false
    }

    fn stuck(v: Verdict) -> String {
        match v {
            Verdict::Stuck(reason) => reason,
            other => panic!("expected Stuck, got {other:?}"),
        }
    }

    // ---- judge -----------------------------------------------------------------------------

    #[test]
    fn a_new_entry_untouched_since_its_record_is_eligible() {
        let c = chain(vec![rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1))]);
        assert_eq!(
            judge(&c, &Blob::Absent, &id("a1"), &never),
            Verdict::Eligible
        );
    }

    #[test]
    fn add_now_close_chain_is_eligible_with_the_last_post() {
        let c = chain(vec![
            rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1)),
            rec("d/a.md", id("a1"), id("a2"), "s2", &at(2)),
            rec("d/a.md", id("a2"), id("a3"), "s1", &at(3)),
        ]);
        assert_eq!(
            judge(&c, &Blob::Absent, &id("a3"), &never),
            Verdict::Eligible
        );
        // The working file at an earlier post of the chain is not the last post.
        let reason = stuck(judge(&c, &Blob::Absent, &id("a2"), &never));
        assert!(reason.contains("working file changed"), "{reason}");
    }

    // mutation: a file that was restored and written again keeps its old records in the chain, so it
    // is stuck; or a chain with a missing write in the middle starts anew.
    #[test]
    fn a_chain_starts_again_where_the_file_went_back_to_head() {
        let c = chain(vec![
            rec("d/a.md", id("h0"), id("a1"), "s1", &at(1)),
            rec("d/a.md", id("a1"), id("a2"), "s1", &at(2)),
            rec("d/a.md", id("h1"), id("b1"), "s1", &at(3)),
            rec("d/a.md", id("b1"), id("b2"), "s2", &at(4)),
        ]);
        assert_eq!(judge(&c, &id("h1"), &id("b2"), &never), Verdict::Eligible);
        let reason = stuck(judge(&c, &id("h1"), &id("xx"), &never));
        assert!(reason.contains("working file changed"), "{reason}");
        for head in ["h0", "a1", "zz"] {
            let reason = stuck(judge(&c, &id(head), &id("b2"), &never));
            assert!(reason.contains("does not match"), "{head}: {reason}");
        }
    }

    // mutation: a gap that a hand commit already took into HEAD keeps the chain stuck; or a gap after
    // the point HEAD holds is passed over.
    // docs/boxes/quality/frictions/2026-12-18-box-flush-leaves-stuck-an-entry-whose-head-version-came-from.md
    #[test]
    fn only_a_gap_after_the_point_head_holds_is_stuck() {
        let c = chain(vec![
            rec("d/a.md", id("h0"), id("a1"), "s0", &at(1)),
            // a1 -> c1 is in no record.
            rec("d/a.md", id("c1"), id("c2"), "s1", &at(2)),
            rec("d/a.md", id("c2"), id("c3"), "s1", &at(3)),
            rec("d/a.md", id("c3"), id("c4"), "s1", &at(4)),
        ]);
        for head in ["c1", "c2", "c3"] {
            assert_eq!(
                judge(&c, &id(head), &id("c4"), &never),
                Verdict::Eligible,
                "{head}"
            );
            let reason = stuck(judge(&c, &id(head), &id("peer"), &never));
            assert!(reason.contains("working file changed"), "{head}: {reason}");
        }
        for head in ["h0", "a1", "peer"] {
            let reason = stuck(judge(&c, &id(head), &id("c4"), &never));
            assert!(reason.contains("does not match"), "{head}: {reason}");
        }
        // HEAD holds the last post, so the gap is in HEAD too.
        let reason = stuck(judge(&c, &id("c4"), &id("peer"), &never));
        assert!(reason.contains("working file changed"), "{reason}");
    }

    // mutation: the chain starts at the first record whose pre HEAD holds, not at the last.
    #[test]
    fn a_blob_that_comes_back_starts_the_chain_at_its_last_record() {
        let c = chain(vec![
            rec("d/a.md", id("h0"), id("a1"), "s1", &at(1)),
            rec("d/a.md", id("h0"), id("b1"), "s1", &at(2)),
        ]);
        assert_eq!(judge(&c, &id("h0"), &id("b1"), &never), Verdict::Eligible);
        let reason = stuck(judge(&c, &id("h0"), &id("a1"), &never));
        assert!(reason.contains("working file changed"), "{reason}");
    }

    #[test]
    fn a_working_blob_equal_to_head_is_done() {
        let c = chain(vec![rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1))]);
        assert_eq!(judge(&c, &id("b9"), &id("b9"), &never), Verdict::Done);
    }

    #[test]
    fn an_unrecorded_edit_is_stuck_and_says_the_working_file_changed() {
        let c = chain(vec![rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1))]);
        let reason = stuck(judge(&c, &Blob::Absent, &id("edited"), &never));
        assert!(reason.contains("working file changed"), "{reason}");
        assert!(reason.contains("last record"), "{reason}");
        assert!(reason.contains("commit the path by hand"), "{reason}");
    }

    // The edit after the last record can be a peer's, and the hand commit takes the whole file. The
    // diff starts at the blob of the last record: a new entry is in neither HEAD nor the index, so a
    // plain one prints nothing for it.
    // mutation: print the hand commit alone or a diff without that blob.
    #[test]
    fn an_unrecorded_edit_reads_the_diff_first() {
        let c = chain(vec![
            rec("d/a.md", id("h0"), id("a1"), "s1", &at(1)),
            rec("d/a.md", id("a1"), id("a2"), "s1", &at(2)),
        ]);
        for head in ["h0", "a1", "a2"] {
            let why = stuck(judge(&c, &id(head), &id("edited"), &never));
            let (diff, commit) = (
                why.find("read `git diff a2 -- d/a.md`, then commit")
                    .expect(&why),
                why.find("git add -- d/a.md && git commit -m").expect(&why),
            );
            assert!(diff < commit, "{head}: {why}");
        }
        // The last record removed the file, so it has no blob to start the diff at.
        let gone = chain(vec![rec("d/a.md", id("h0"), Blob::Absent, "s1", &at(1))]);
        let why = stuck(judge(&gone, &id("h0"), &id("edited"), &never));
        assert!(
            why.contains("read `git diff --no-index /dev/null -- d/a.md`, then commit"),
            "{why}"
        );
    }

    // mutation: a command of a reason without the root, the restore with a path that the shell opens
    // from the reader's directory, or a cut that ends the root at its own ` diff `.
    #[test]
    fn every_command_of_a_reason_names_the_root_for_a_reader_away_from_it() {
        let c = chain(vec![rec("d/a.md", id("h0"), id("a1"), "s1", &at(1))]);
        let new = chain(vec![rec("d/a.md", id("h0"), Blob::Absent, "s1", &at(1))]);
        for (root, word) in [
            ("/r", "/r"),
            ("/a b/r", "'/a b/r'"),
            ("/a diff b/r", "'/a diff b/r'"),
            ("/it's/r", r"'/it'\''s/r'"),
        ] {
            let away = Some(Path::new(root));
            let git = format!("git -C {word}");
            let commit = format!("{git} commit -m 'docs: d/a.md' -- d/a.md");
            let add = format!("{git} add -- d/a.md && {commit}");
            let kept = super::super::new::quoted_root(Path::new(&format!("{root}/d/a.md")));
            let changed = "the working file changed after its last record";
            let gone = format!(
                "the file was deleted after its last record (`{git} cat-file -p a1 > {kept}` restores it)"
            );
            for (c, work, what, start, by_hand) in [
                (&c, id("edited"), changed, "a1", &add),
                (&new, id("edited"), changed, "--no-index /dev/null", &add),
                (&c, Blob::Absent, gone.as_str(), "HEAD", &commit),
            ] {
                let why = stuck(judge_away(c, &id("h0"), &work, &never, away));
                assert_eq!(
                    why,
                    format!(
                        "{what}; read `{git} diff {start} -- d/a.md`, then commit the path by hand to \
                         settle it: {by_hand}"
                    )
                );
                // The views cut the reason into its parts again.
                assert_eq!(
                    split_advice(&why, "d/a.md"),
                    Some((what, format!("its `{git} diff {start}`"), by_hand.as_str()))
                );
                assert_eq!(
                    with_short_diff(&why, "d/a.md"),
                    format!(
                        "{what}; read its `git diff {start}`, then commit the path by hand to settle \
                         it: {by_hand}"
                    )
                );
                let named = naming_last_commit(why.clone(), "d/a.md", || Some("abc".into()));
                assert!(
                    named.starts_with(&format!(
                        "{what}; the last commit of d/a.md is abc; read `git"
                    )),
                    "{named}"
                );
            }
        }
    }

    // mutation: name the root for a reader who stands in it, or for none.
    #[test]
    fn a_reader_is_away_unless_it_stands_in_the_root() {
        let here = std::fs::canonicalize(std::env::current_dir().unwrap()).unwrap();
        assert_eq!(away_from(&here), None);
        let above = here.parent().unwrap();
        assert_eq!(away_from(above), Some(above), "a reader in a subdirectory");
        let below = here.join("src");
        assert_eq!(away_from(&below), Some(below.as_path()));
    }

    // An agent that edits the entry it just added with `edit_file` has no record for that edit. The
    // reason prints the one line that settles it, so the way out is one call, not five.
    // docs/boxes/quality/frictions/2026-12-14-box-add-then-edit-file-on-the-same-entry-flush-refuses-with.md
    #[test]
    fn an_unrecorded_edit_prints_the_line_that_commits_it() {
        let c = chain(vec![rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1))]);
        let reason = stuck(judge(&c, &Blob::Absent, &id("edited"), &never));
        assert!(
            reason.contains("git add -- d/a.md && git commit -m"),
            "the reason must print the line to run: {reason}"
        );
        assert!(reason.contains("-- d/a.md"), "{reason}");
    }

    #[test]
    fn a_peer_commit_of_another_blob_is_stuck_and_says_head_changed() {
        let c = chain(vec![rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1))]);
        // HEAD holds a version that is neither the recorded pre nor the working file.
        let reason = stuck(judge(&c, &id("peer"), &id("a1"), &never));
        assert!(
            reason.contains("HEAD holds a version of d/a.md this chain did not start from"),
            "{reason}"
        );
        assert!(reason.contains("commit the path by hand"), "{reason}");
    }

    // HEAD at a point of the chain (a hand commit of a state the session had written) leaves nothing
    // unexplained: what a flush would commit is the records after that point, so it is eligible. A
    // HEAD on no point of the chain, or a working file past the last record, stays stuck.
    // docs/boxes/quality/frictions/2026-12-18-box-flush-leaves-stuck-an-entry-whose-head-version-came-from.md
    #[test]
    fn a_head_at_a_point_of_the_chain_is_eligible_for_the_records_after_it() {
        let c = chain(vec![
            rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1)),
            rec("d/a.md", id("a1"), id("a2"), "s2", &at(2)),
            rec("d/a.md", id("a2"), id("a3"), "s1", &at(3)),
        ]);
        // HEAD holds the first post, the middle post, as a hand commit left it.
        assert_eq!(judge(&c, &id("a1"), &id("a3"), &never), Verdict::Eligible);
        assert_eq!(judge(&c, &id("a2"), &id("a3"), &never), Verdict::Eligible);
        // The working file moved past the last record: the hand commit does not explain it.
        let reason = stuck(judge(&c, &id("a2"), &id("edited"), &never));
        assert!(reason.contains("working file changed"), "{reason}");
        // HEAD on no point of the chain.
        let reason = stuck(judge(&c, &id("peer"), &id("a3"), &never));
        assert!(reason.contains("did not start from"), "{reason}");
        // HEAD at the last post: the edit after it is the only thing the records do not explain.
        let reason = stuck(judge(&c, &id("a3"), &id("edited"), &never));
        assert!(reason.contains("working file changed"), "{reason}");
        // A gap after the version HEAD holds stays stuck.
        let gap = chain(vec![
            rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1)),
            rec("d/a.md", id("zz"), id("a3"), "s1", &at(2)),
        ]);
        let reason = stuck(judge(&gap, &id("a1"), &id("a3"), &never));
        assert!(
            reason.contains("does not match the previous post"),
            "{reason}"
        );
        // A hold still keeps the path.
        let held = |_: &str| true;
        let reason = stuck(judge(&c, &id("a2"), &id("a3"), &held));
        assert!(reason.contains("the hold of session"), "{reason}");
    }

    #[test]
    fn a_stuck_reason_that_sends_to_the_diff_names_the_last_commit_before_it() {
        let c = chain(vec![rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1))]);
        let asked = std::cell::Cell::new(0);
        let last = || {
            asked.set(asked.get() + 1);
            Some("abc1234 2026-12-10 docs: scrub".to_string())
        };
        // HEAD off the chain: the commit is named, in front of the diff to read.
        let why = stuck(judge(&c, &id("peer"), &id("a1"), &never));
        let named = naming_last_commit(why.clone(), "d/a.md", last);
        assert!(
            named.contains(
                "did not start from; the last commit of d/a.md is abc1234 2026-12-10 docs: scrub; \
                 read `git diff peer -- "
            ),
            "{named}"
        );
        // Nothing else of the reason moves.
        assert_eq!(
            named.replace(
                "; the last commit of d/a.md is abc1234 2026-12-10 docs: scrub",
                ""
            ),
            why
        );
        // A hold's reason has no diff to read: it stays as it is, and git is not asked.
        let held = |_: &str| true;
        let why = stuck(judge(&c, &id("a1"), &id("a1x"), &held));
        assert!(why.contains("the hold of session"), "{why}");
        assert_eq!(naming_last_commit(why.clone(), "d/a.md", last), why);
        assert_eq!(
            asked.get(),
            1,
            "git is asked once, for the reason that reads the diff"
        );
        // A path with no commit there leaves the reason as it was.
        let why = stuck(judge(&c, &id("peer"), &id("a1"), &never));
        assert_eq!(naming_last_commit(why.clone(), "d/a.md", || None), why);
    }

    #[test]
    fn a_gap_in_the_chain_is_stuck() {
        // The first link is sound; the gap is on the second link, so a check of the first
        // link alone passes it.
        let c = chain(vec![
            rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1)),
            rec("d/a.md", id("a1"), id("a2"), "s1", &at(2)),
            rec("d/a.md", id("zz"), id("a3"), "s1", &at(3)),
        ]);
        let reason = stuck(judge(&c, &Blob::Absent, &id("a3"), &never));
        assert!(
            reason.contains("does not match the previous post"),
            "{reason}"
        );
        assert!(reason.contains("commit the path by hand"), "{reason}");
    }

    // A chain stuck on HEAD or on a gap is settled by a hand commit after the caller reads the diff:
    // both reasons print the diff to read and the line to run, so the way out is two calls.
    // docs/boxes/quality/frictions/2026-12-18-box-flush-leaves-stuck-an-entry-whose-head-version-came-from.md
    #[test]
    fn a_chain_stuck_on_head_or_on_a_gap_prints_the_diff_and_the_line_that_commits_it() {
        let peer = chain(vec![rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1))]);
        let gap = chain(vec![
            rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1)),
            rec("d/a.md", id("zz"), id("a3"), "s1", &at(2)),
        ]);
        let gaps = chain(vec![
            rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1)),
            rec("d/a.md", id("yy"), id("a2"), "s1", &at(2)),
            rec("d/a.md", id("zz"), id("a3"), "s1", &at(3)),
        ]);
        let removed = chain(vec![rec("d/a.md", id("v0"), id("a1"), "s1", &at(1))]);
        // The diff of a gap starts at the last post before the first gap: the entry may be new, and
        // the index does not hold it.
        for (reason, diff, gone) in [
            (
                stuck(judge(&peer, &id("peer"), &id("a1"), &never)),
                "read `git diff peer -- d/a.md`",
                false,
            ),
            (
                stuck(judge(&gap, &Blob::Absent, &id("a3"), &never)),
                "read `git diff a1 -- d/a.md`",
                false,
            ),
            (
                stuck(judge(&gaps, &Blob::Absent, &id("a3"), &never)),
                "read `git diff a1 -- d/a.md`",
                false,
            ),
            // A blob is not compared with a file that is gone.
            (
                stuck(judge(&gap, &id("a1x"), &Blob::Absent, &never)),
                "read `git diff HEAD -- d/a.md`",
                true,
            ),
            // A peer's commit removed the path.
            (
                stuck(judge(&removed, &Blob::Absent, &id("edited"), &never)),
                "HEAD does not hold d/a.md, but this chain started from a version of it; \
                 read `git diff --no-index /dev/null -- d/a.md`",
                false,
            ),
        ] {
            assert!(reason.contains(diff), "{reason}");
            // `git add` of a file that is gone fails when the deletion is staged.
            let commit = match gone {
                true => "settle it: git commit -m 'docs: d/a.md' -- d/a.md",
                false => "settle it: git add -- d/a.md && git commit -m 'docs: d/a.md' -- d/a.md",
            };
            assert!(
                reason.ends_with(commit),
                "the reason must print the line to run: {reason}"
            );
        }
    }

    #[test]
    fn a_held_session_in_the_chain_is_stuck_and_names_it() {
        let c = chain(vec![
            rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1)),
            // A gap as well: the held session is named first, the order is fixed.
            rec("d/a.md", id("zz"), id("a3"), "abcdef0123456789", &at(2)),
        ]);
        let held = |s: &str| s == "abcdef0123456789";
        let reason = stuck(judge(&c, &Blob::Absent, &id("a3"), &held));
        assert!(reason.contains("abcdef01"), "{reason}");
        assert!(
            !reason.contains("abcdef012"),
            "only the first 8 characters: {reason}"
        );
        assert!(reason.contains("hold of session abcdef01"), "{reason}");
        assert!(!reason.contains("by hand"), "{reason}");
        assert!(
            reason.contains("scripts/hold-publish.sh release")
                && reason.contains("no other session may commit it"),
            "{reason}"
        );
        // Without the hold the same chain is stuck on the gap.
        let reason = stuck(judge(&c, &Blob::Absent, &id("a3"), &never));
        assert!(reason.contains("previous post"), "{reason}");
        // A working file that equals HEAD is Done: nothing is left to publish, hold or no hold.
        assert_eq!(judge(&c, &id("a3"), &id("a3"), &held), Verdict::Done);
    }
    #[test]
    fn a_pending_new_entry_deleted_by_hand_is_done() {
        // HEAD never held it and the working file is gone: nothing to commit.
        let c = chain(vec![rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1))]);
        assert_eq!(
            judge(&c, &Blob::Absent, &Blob::Absent, &never),
            Verdict::Done
        );
    }

    #[test]
    fn an_existing_entry_deleted_by_hand_is_stuck_and_names_the_file_and_the_way_back() {
        let c = chain(vec![rec("d/a.md", id("v1"), id("v2"), "s1", &at(1))]);
        let reason = stuck(judge(&c, &id("v1"), &Blob::Absent, &never));
        assert!(reason.contains("the file was deleted"), "{reason}");
        assert!(
            reason.contains("`git cat-file -p v2 > d/a.md`"),
            "the restore names the post and the path: {reason}"
        );
        assert!(
            reason.ends_with(&commit_by_hand("d/a.md", true, None)),
            "{reason}"
        );
    }

    // mutation: print the path of the restore command as it is, so `> d/my a.md` empties `d/my`.
    #[test]
    fn the_restore_of_a_deleted_file_quotes_its_path() {
        let c = chain(vec![rec("d/my a.md", id("v1"), id("v2"), "s1", &at(1))]);
        let reason = stuck(judge(&c, &id("v1"), &Blob::Absent, &never));
        let file = crate::cli::boxes::promote::quoted("d/my a.md");
        assert_ne!(file, "d/my a.md", "control: the path needs quotes");
        assert!(
            reason.contains(&format!("`git cat-file -p v2 > {file}`")),
            "{reason}"
        );
    }

    #[test]
    fn a_gap_followed_by_a_hand_commit_is_done() {
        let c = chain(vec![
            rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1)),
            rec("d/a.md", id("zz"), id("a3"), "s1", &at(2)),
        ]);
        // The gap makes the chain stuck while HEAD lacks the file; committing the working file
        // by hand (head != first pre, work == head) settles it.
        assert!(matches!(
            judge(&c, &Blob::Absent, &id("a3"), &never),
            Verdict::Stuck(_)
        ));
        assert_eq!(judge(&c, &id("a3"), &id("a3"), &never), Verdict::Done);
    }

    #[test]
    fn a_chain_with_no_net_change_is_done() {
        let c = chain(vec![
            rec("d/a.md", id("v1"), id("v2"), "s1", &at(1)),
            rec("d/a.md", id("v2"), id("v1"), "s1", &at(2)),
        ]);
        // head == first pre == last post == work.
        assert_eq!(judge(&c, &id("v1"), &id("v1"), &never), Verdict::Done);
    }

    #[test]
    fn a_reverted_edit_is_done() {
        // The record says v2, the file was put back to what HEAD holds.
        let c = chain(vec![rec("d/a.md", id("v1"), id("v2"), "s1", &at(1))]);
        assert_eq!(judge(&c, &id("v1"), &id("v1"), &never), Verdict::Done);
    }

    #[test]
    fn a_chain_that_removes_a_path_is_eligible_when_the_file_is_gone() {
        // A move writes the old path with post Absent.
        let c = chain(vec![rec("d/old.md", id("o1"), Blob::Absent, "s1", &at(1))]);
        assert_eq!(
            judge(&c, &id("o1"), &Blob::Absent, &never),
            Verdict::Eligible
        );
    }

    // ---- records ---------------------------------------------------------------------------

    fn scratch() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn session_file(root: &Path, session: &str) -> std::path::PathBuf {
        root.join(BATCH_DIR).join(format!("{session}.jsonl"))
    }

    #[test]
    fn a_record_is_one_json_line_with_the_box_key_named_box() {
        let r = rec("d/a.md", Blob::Absent, id("abc123"), "s1", &at(1));
        let line = serde_json::to_string(&r).unwrap();
        let v: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["box"], "bugs");
        assert_eq!(v["pre"], "absent");
        assert_eq!(v["post"], "abc123");
        assert!(v.get("box_key").is_none());
        assert_eq!(serde_json::from_str::<BatchRecord>(&line).unwrap(), r);
        // A blob that is not hex is refused.
        assert!(serde_json::from_str::<Blob>("\"not hex!\"").is_err());
        assert!(serde_json::from_str::<Blob>("\"\"").is_err());
    }

    #[test]
    fn record_write_creates_the_folder_and_its_gitignore() {
        let root = scratch();
        let a = rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1));
        let b = rec("d/a.md", id("a1"), id("a2"), "s1", &at(2));
        record_write(root.path(), &a).unwrap();
        let ignore = root.path().join(BATCH_DIR).join(".gitignore");
        assert!(std::fs::read_to_string(&ignore).unwrap().contains("*\n"));
        record_write(root.path(), &b).unwrap();
        let text = std::fs::read_to_string(session_file(root.path(), "s1")).unwrap();
        assert_eq!(text.lines().count(), 2, "{text}");
        let set = read_records(root.path()).unwrap();
        assert_eq!(set.by_session["s1"], vec![a, b]);
        assert!(set.torn.is_empty());
    }

    #[test]
    fn record_write_refuses_a_session_that_is_not_a_file_name() {
        let root = scratch();
        // Each of these is caught by its own check: `.jsonl` appended to `..`, `.` or the empty
        // name is a valid file name, and a backslash or NUL is not a separator on Linux.
        for bad in ["", ".", "..", "a/b", "a\\b", "a\0b"] {
            let r = rec("d/a.md", Blob::Absent, id("a1"), bad, &at(1));
            let err = record_write(root.path(), &r).unwrap_err().to_string();
            assert!(
                err.contains("not usable as a session file name"),
                "{bad:?}: {err}"
            );
        }
        let dir = root.path().join(BATCH_DIR);
        let files: Vec<_> = std::fs::read_dir(&dir)
            .map(|d| d.map(|e| e.unwrap().file_name()).collect())
            .unwrap_or_default();
        assert!(
            files.iter().all(|f| f == ".gitignore"),
            "nothing was written: {files:?}"
        );
    }

    #[test]
    fn one_rule_names_a_usable_session_for_every_session_file() {
        for bad in ["", ".", "..", "a/b", "a\\b", "a\0b"] {
            assert!(valid_session_name(bad).is_err(), "{bad:?}");
            assert!(session_file_name(bad).is_err(), "{bad:?}");
        }
        for good in ["s1", "0a1b2c3d-4e5f", "a.b", "...", "a b"] {
            assert!(valid_session_name(good).is_ok(), "{good:?}");
            assert_eq!(session_file_name(good).unwrap(), format!("{good}.jsonl"));
        }
    }

    #[test]
    fn record_time_is_fixed_width_and_sorts_in_time_order() {
        use std::time::{Duration, UNIX_EPOCH};
        assert_eq!(
            record_time(UNIX_EPOCH + Duration::from_micros(1_700_000_000_123_456)),
            "2023-11-14T22:13:20.123456Z"
        );
        // Times of different magnitudes, in time order: the strings sort the same way.
        let micros = [
            0u64,
            1,
            999_999,
            1_000_000,
            59_999_999,
            3_600_000_000,
            86_400_000_000,
            1_700_000_000_000_000,
            1_700_000_000_000_001,
            4_000_000_000_999_999,
        ];
        let strings: Vec<String> = micros
            .iter()
            .map(|m| record_time(UNIX_EPOCH + Duration::from_micros(*m)))
            .collect();
        assert!(strings.iter().all(|s| s.len() == 27 && is_record_time(s)));
        let mut sorted = strings.clone();
        sorted.sort();
        assert_eq!(sorted, strings);
    }

    #[test]
    fn record_write_refuses_a_time_that_is_not_the_record_shape() {
        let root = scratch();
        for bad in [
            "2026-11-22T06:25:25Z",
            "2026-11-22T06:25:25.123456+00:00",
            "2026-11-22 06:25:25.123456Z",
            "2026-11-22T06:25:25.12345Z",
            "2026-11-22T06:25:25.12345xZ",
            "t1",
            "",
        ] {
            let r = rec("d/a.md", Blob::Absent, id("a1"), "s1", bad);
            let err = record_write(root.path(), &r).unwrap_err().to_string();
            assert!(err.contains("not a record time"), "{bad:?}: {err}");
        }
        assert!(!session_file(root.path(), "s1").exists());
        let ok = rec(
            "d/a.md",
            Blob::Absent,
            id("a1"),
            "s1",
            "2026-11-22T06:25:25.123456Z",
        );
        record_write(root.path(), &ok).unwrap();
    }

    #[test]
    fn reading_a_missing_folder_gives_an_empty_set() {
        let root = scratch();
        let set = read_records(root.path()).unwrap();
        assert!(set.by_session.is_empty() && set.torn.is_empty());
    }

    #[test]
    fn a_torn_last_line_is_listed_and_skipped() {
        let root = scratch();
        let a = rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1));
        let b = rec("d/b.md", Blob::Absent, id("b1"), "s1", &at(2));
        record_write(root.path(), &a).unwrap();
        record_write(root.path(), &b).unwrap();
        // A crash in the middle of an append leaves half a line and no newline.
        let file = session_file(root.path(), "s1");
        let mut text = std::fs::read_to_string(&file).unwrap();
        text.push_str("{\"box\":\"bugs\",\"pa");
        std::fs::write(&file, &text).unwrap();

        let set = read_records(root.path()).unwrap();
        assert_eq!(set.torn, vec![("s1.jsonl".to_string(), 3)]);
        assert_eq!(set.by_session["s1"], vec![a.clone(), b.clone()]);

        // The next append does not glue to the torn text: the new record survives.
        let c = rec("d/c.md", Blob::Absent, id("c1"), "s1", &at(3));
        record_write(root.path(), &c).unwrap();
        let set = read_records(root.path()).unwrap();
        assert_eq!(set.torn, vec![("s1.jsonl".to_string(), 3)]);
        assert_eq!(set.by_session["s1"], vec![a, b, c]);
    }

    #[test]
    fn a_torn_line_in_the_middle_is_listed_and_the_records_around_it_survive() {
        let root = scratch();
        let a = rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1));
        let b = rec("d/b.md", Blob::Absent, id("b1"), "s1", &at(2));
        let dir = root.path().join(BATCH_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        let text = format!(
            "{}\nnot json at all\n\n{}\n",
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap()
        );
        std::fs::write(dir.join("s1.jsonl"), text).unwrap();
        let set = read_records(root.path()).unwrap();
        // 1-based line number; the blank line 3 is not torn.
        assert_eq!(set.torn, vec![("s1.jsonl".to_string(), 2)]);
        assert_eq!(set.by_session["s1"], vec![a, b]);
    }

    #[test]
    fn chains_merge_records_of_two_sessions_by_time() {
        let root = scratch();
        // Two sessions interleave on one path: s1 writes at 1, 3, 5 and s2 at 2, 4 (written to
        // disk session by session, so file order alone is not time order).
        let r1 = rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1));
        let r2 = rec("d/a.md", id("a1"), id("a2"), "s2", &at(2));
        let r3 = rec("d/a.md", id("a2"), id("a3"), "s1", &at(3));
        let r4 = rec("d/a.md", id("a3"), id("a4"), "s2", &at(4));
        let r5 = rec("d/a.md", id("a4"), id("a5"), "s1", &at(5));
        let other = rec("d/b.md", Blob::Absent, id("b1"), "s2", &at(0));
        // Two records with the same time in one file.
        let tie1 = rec("d/c.md", Blob::Absent, id("c1"), "s2", &at(9));
        let tie2 = rec("d/c.md", id("c1"), id("c2"), "s2", &at(9));
        for r in [&r5, &r1, &r3, &r4, &r2, &other, &tie1, &tie2] {
            record_write(root.path(), r).unwrap();
        }
        let set = read_records(root.path()).unwrap();
        let cs = chains(&set);
        assert_eq!(cs.len(), 3);
        let a = cs.iter().find(|c| c.path == "d/a.md").unwrap();
        assert_eq!(a.records, vec![r1, r2, r3, r4, r5]);
        let c = cs.iter().find(|c| c.path == "d/c.md").unwrap();
        assert_eq!(c.records, vec![tie1, tie2], "ties keep file order");
        assert_eq!(
            cs.iter().find(|c| c.path == "d/b.md").unwrap().records,
            vec![other]
        );
    }

    // mutation: `remove_paths` leaves `<sid>.last` of a deleted session file, or `session_files`
    // takes `.last` files for record files.
    #[test]
    fn the_kept_flush_outcome_goes_with_its_session_file_and_is_no_record_file() {
        let root = scratch();
        let r = rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1));
        record_write(root.path(), &r).unwrap();
        write_last(root.path(), "s1", "failed", "a hook said no").unwrap();
        write_last(root.path(), "s2", "stands", "check the tip").unwrap();
        let kept = read_last(root.path());
        assert_eq!(kept["s1"].kind, "failed");
        assert_eq!(kept["s1"].reason, "a hook said no");
        assert!(is_record_time(&kept["s1"].at));
        assert_eq!(kept.len(), 2);
        // Neither `.last` file is a session file, a record or a torn line.
        let set = read_records(root.path()).unwrap();
        assert_eq!(set.by_session.keys().collect::<Vec<_>>(), vec!["s1"]);
        assert!(set.torn.is_empty(), "{:?}", set.torn);
        assert_eq!(session_files(root.path()).unwrap().len(), 1);
        // The file of s1 goes: its outcome goes with it; the outcome of s2 (no file) stays.
        let paths: BTreeSet<String> = ["d/a.md".to_string()].into();
        remove_paths(root.path(), &paths).unwrap();
        assert!(!session_file(root.path(), "s1").exists());
        let kept = read_last(root.path());
        assert_eq!(kept.keys().collect::<Vec<_>>(), vec!["s2"]);
        // Clearing one that is not kept is no error.
        clear_last(root.path(), "s1").unwrap();
        clear_last(root.path(), "s2").unwrap();
        assert!(read_last(root.path()).is_empty());
        assert!(write_last(root.path(), "a/b", "failed", "x").is_err());
    }

    #[test]
    fn remove_paths_deletes_an_emptied_file_and_keeps_other_records() {
        let root = scratch();
        let s1a = rec("d/a.md", Blob::Absent, id("a1"), "s1", &at(1));
        let s1b = rec("d/b.md", Blob::Absent, id("b1"), "s1", &at(2));
        let s2a = rec("d/a.md", id("a1"), id("a2"), "s2", &at(3));
        for r in [&s1a, &s1b, &s2a] {
            record_write(root.path(), r).unwrap();
        }
        // A torn line stays in a file that keeps a record.
        let f1 = session_file(root.path(), "s1");
        let mut text = std::fs::read_to_string(&f1).unwrap();
        text.push_str("torn\n");
        std::fs::write(&f1, text).unwrap();

        let paths: BTreeSet<String> = ["d/a.md".to_string()].into();
        remove_paths(root.path(), &paths).unwrap();

        assert!(
            !session_file(root.path(), "s2").exists(),
            "emptied file is deleted"
        );
        assert!(root.path().join(BATCH_DIR).join(".gitignore").exists());
        let set = read_records(root.path()).unwrap();
        assert_eq!(set.by_session.keys().collect::<Vec<_>>(), vec!["s1"]);
        assert_eq!(set.by_session["s1"], vec![s1b]);
        assert_eq!(set.torn, vec![("s1.jsonl".to_string(), 2)]);

        // A path with no record changes nothing.
        let before = std::fs::read_to_string(&f1).unwrap();
        let none: BTreeSet<String> = ["nope".to_string()].into();
        remove_paths(root.path(), &none).unwrap();
        assert_eq!(std::fs::read_to_string(&f1).unwrap(), before);

        // The last record goes: the file goes with it, torn line included.
        let paths: BTreeSet<String> = ["d/b.md".to_string()].into();
        remove_paths(root.path(), &paths).unwrap();
        assert!(!f1.exists(), "a file with no record left is deleted");
        let set = read_records(root.path()).unwrap();
        assert!(set.by_session.is_empty() && set.torn.is_empty());
    }

    // ---- git -------------------------------------------------------------------------------

    fn g(root: &Path, args: &[&str]) -> String {
        let out = git(root)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        g(dir.path(), &["init", "-q", "-b", "main"]);
        dir
    }

    fn put(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn blob_of_writes_the_object() {
        let dir = repo();
        let root = dir.path();
        put(root, "d/a.md", "hello\n");
        // The id without writing: the object is not in the store yet.
        let expected = g(root, &["hash-object", "--", "d/a.md"]);
        let absent = git(root)
            .args(["cat-file", "-e", &expected])
            .status()
            .unwrap();
        assert!(
            !absent.success(),
            "the object must not exist before the call"
        );

        let got = blob_of(root, "d/a.md").unwrap();
        assert_eq!(got, Blob::Id(expected.clone()));
        let present = git(root)
            .args(["cat-file", "-e", &expected])
            .status()
            .unwrap();
        assert!(present.success(), "blob_of must write the object");
    }

    // mutation: pass `-w` in `blob_with` for `write == false`; the view then writes objects.
    #[test]
    fn blob_read_names_the_blob_and_writes_nothing() {
        let dir = repo();
        let root = dir.path();
        put(root, "d/a.md", "read only\n");
        let expected = g(root, &["hash-object", "--", "d/a.md"]);
        assert_eq!(
            blob_read(root, "d/a.md").unwrap(),
            Blob::Id(expected.clone())
        );
        let present = git(root)
            .args(["cat-file", "-e", &expected])
            .status()
            .unwrap();
        assert!(!present.success(), "blob_read must not write the object");
        assert_eq!(blob_read(root, "d/none.md").unwrap(), Blob::Absent);
    }

    #[cfg(unix)]
    #[test]
    fn blob_of_a_missing_file_is_absent_and_a_link_or_a_folder_is_an_error() {
        let dir = repo();
        let root = dir.path();
        assert_eq!(blob_of(root, "d/none.md").unwrap(), Blob::Absent);
        put(root, "d/a.md", "x\n");
        std::os::unix::fs::symlink("a.md", root.join("d/link.md")).unwrap();
        let err = blob_of(root, "d/link.md").unwrap_err().to_string();
        assert!(err.contains("symbolic link"), "{err}");
        let err = blob_of(root, "d").unwrap_err().to_string();
        assert!(err.contains("not a regular file"), "{err}");
    }

    #[test]
    fn head_blob_reads_the_committed_version_and_absent_when_there_is_none() {
        let dir = repo();
        let root = dir.path();
        // A branch with no commit is not a commit to read from: an error, not Absent.
        let err = head_blob(root, "HEAD", "d/a.md").unwrap_err().to_string();
        assert!(err.contains("not a commit"), "{err}");
        put(root, "d/a.md", "one\n");
        g(root, &["add", "-A"]);
        g(root, &["commit", "-q", "-m", "first"]);
        let committed = blob_of(root, "d/a.md").unwrap();
        assert_eq!(head_blob(root, "HEAD", "d/a.md").unwrap(), committed);
        // The working file moves on, HEAD does not.
        put(root, "d/a.md", "two\n");
        assert_eq!(head_blob(root, "HEAD", "d/a.md").unwrap(), committed);
        assert_ne!(blob_of(root, "d/a.md").unwrap(), committed);
        // A path HEAD does not hold, in a folder it does and in one it does not.
        assert_eq!(head_blob(root, "HEAD", "d/b.md").unwrap(), Blob::Absent);
        assert_eq!(head_blob(root, "HEAD", "zz/b.md").unwrap(), Blob::Absent);
    }

    #[test]
    fn head_blob_in_a_subfolder_root_is_relative_to_that_folder() {
        let dir = repo();
        put(dir.path(), "sub/d/a.md", "one\n");
        g(dir.path(), &["add", "-A"]);
        g(dir.path(), &["commit", "-q", "-m", "first"]);
        let sub = dir.path().join("sub");
        let in_sub = blob_of(&sub, "d/a.md").unwrap();
        assert!(matches!(in_sub, Blob::Id(_)));
        assert_eq!(head_blob(&sub, "HEAD", "d/a.md").unwrap(), in_sub);
    }

    #[test]
    fn head_blob_outside_a_repository_is_an_error() {
        let dir = scratch();
        assert!(head_blob(dir.path(), "HEAD", "a.md").is_err());
    }
    #[test]
    fn head_blob_refuses_a_base_that_is_not_a_commit() {
        let dir = repo();
        let root = dir.path();
        put(root, "d/a.md", "one\n");
        g(root, &["add", "-A"]);
        g(root, &["commit", "-q", "-m", "first"]);
        let err = head_blob(root, "no-such-branch", "d/a.md")
            .unwrap_err()
            .to_string();
        assert!(err.contains("not a commit"), "{err}");
        // A blob id is an object, but not a commit.
        let blob = g(root, &["rev-parse", "HEAD:d/a.md"]);
        assert!(head_blob(root, &blob, "d/a.md").is_err());
    }

    #[test]
    fn a_path_that_is_absolute_or_climbs_out_is_refused() {
        let dir = repo();
        let root = dir.path();
        put(root, "d/a.md", "one\n");
        g(root, &["add", "-A"]);
        g(root, &["commit", "-q", "-m", "first"]);
        let outside = dir.path().join("d/a.md");
        for bad in [outside.to_str().unwrap(), "../a.md", "d/../../a.md"] {
            let e1 = blob_of(root, bad).unwrap_err().to_string();
            let e2 = head_blob(root, "HEAD", bad).unwrap_err().to_string();
            assert!(
                e1.contains("not a path inside the repository"),
                "{bad}: {e1}"
            );
            assert!(
                e2.contains("not a path inside the repository"),
                "{bad}: {e2}"
            );
        }
        // The same file by a relative path still reads.
        assert!(matches!(blob_of(root, "d/a.md").unwrap(), Blob::Id(_)));
    }
}
