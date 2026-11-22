//! Batch records: what a write to a box in `commit: batched` mode leaves behind until a flush
//! commits it.
//!
//! Each session appends one JSON line per write to `<root>/.codescout/state/batched/<session>.jsonl`:
//! the path, and the git blob the file held before the write (`pre`) and after it (`post`). The
//! records of one path, from every session and ordered by time, form a chain. [`judge`] reads a
//! chain against the blob HEAD holds and the blob the working file holds, and says whether a flush
//! may commit the path, whether someone already committed it, or why it is stuck.
//!
//! No function here takes a lock: the caller holds the write lock of the box. `at` is an RFC 3339
//! UTC time of fixed width, so ordering by `at` is ordering as a string.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::run_verb::make_state_dir;

/// The folder of the session files, relative to the root of the repository.
pub const BATCH_DIR: &str = ".codescout/state/batched";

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

/// A `git` process in `root`, free of the variables a hook sets for another repository.
fn git(root: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(root);
    for var in ["GIT_DIR", "GIT_WORK_TREE", "GIT_PREFIX", "GIT_INDEX_FILE"] {
        c.env_remove(var);
    }
    c
}

/// The blob of the working file `rel` (relative to `root`), written to the object store. A file
/// that does not exist is `Absent`; a symbolic link or anything that is not a regular file is an
/// error, as is any other failure to read it.
pub fn blob_of(root: &Path, rel: &str) -> Result<Blob> {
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
    let out = git(root)
        .args(["hash-object", "-w", "--", rel])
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

/// The blob `base` (a commit, usually `HEAD`) holds at `rel`, relative to `root`; `Absent` when it
/// holds nothing there, including a repository with no commit yet. Any other failure is an error.
pub fn head_blob(root: &Path, base: &str, rel: &str) -> Result<Blob> {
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

fn session_file_name(session: &str) -> Result<String> {
    if session.is_empty()
        || session == "."
        || session == ".."
        || session.contains(['/', '\\', '\0'])
    {
        bail!("`{session}` is not usable as a session file name");
    }
    Ok(format!("{session}.jsonl"))
}

/// Append `rec` as one line to the file of its session, making the folder (with a `.gitignore` of
/// `*`) on first use. A file whose last line was cut short gets a newline first, so the new record
/// does not join the torn text.
pub fn record_write(root: &Path, rec: &BatchRecord) -> Result<()> {
    let dir = root.join(BATCH_DIR);
    make_state_dir(&dir)?;
    let file = dir.join(session_file_name(&rec.session)?);
    let mut line = serde_json::to_string(rec).context("cannot serialise a batch record")?;
    line.push('\n');
    let needs_break = match std::fs::read(&file) {
        Ok(bytes) => bytes.last().is_some_and(|b| *b != b'\n'),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", file.display())),
    };
    if needs_break {
        line.insert(0, '\n');
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
        .with_context(|| format!("cannot open {}", file.display()))?;
    f.write_all(line.as_bytes())
        .with_context(|| format!("cannot append to {}", file.display()))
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
    /// HEAD holds the first `pre` and the working file holds the last `post`: commit it.
    Eligible,
    /// The working file already equals HEAD: someone committed it, only the records are left.
    Done,
    /// A flush must not touch it; the text says what differs.
    Stuck(String),
}

/// Judge `chain` against the blob HEAD holds (`head`) and the blob of the working file (`work`).
/// `held` says whether a session holds a publish hold. The checks run in this order and the
/// `Stuck` text names the first that fails: a held session; a link between two records that does
/// not match; HEAD holding another version than the first `pre` (unless the working file equals
/// HEAD, which is `Done`); the working file differing from the last `post`.
pub fn judge(chain: &Chain, head: &Blob, work: &Blob, held: &dyn Fn(&str) -> bool) -> Verdict {
    let (Some(first), Some(last)) = (chain.records.first(), chain.records.last()) else {
        return Verdict::Stuck("the chain has no records".to_string());
    };
    if let Some(r) = chain.records.iter().find(|r| held(&r.session)) {
        let sid: String = r.session.chars().take(8).collect();
        return Verdict::Stuck(format!(
            "session {sid} holds a publish hold; release the hold or end that session first"
        ));
    }
    for pair in chain.records.windows(2) {
        if pair[1].pre != pair[0].post {
            return Verdict::Stuck(
                "a record's pre does not match the previous post, so a write is missing from \
                 the records; compare the file with HEAD and commit it by hand"
                    .to_string(),
            );
        }
    }
    if *head != first.pre {
        if work == head {
            return Verdict::Done;
        }
        return Verdict::Stuck(
            "HEAD holds another version of this path than the one the first record started \
             from; someone committed it, so compare the working file with HEAD and commit it \
             by hand"
                .to_string(),
        );
    }
    if *work != last.post {
        return Verdict::Stuck(if *work == Blob::Absent {
            "the pending file was deleted after its last record".to_string()
        } else {
            "the working file changed after its last record; commit it by hand or restore it"
                .to_string()
        });
    }
    Verdict::Eligible
}

/// Rewrite each session file without the records of `paths`; a file left with no line is deleted.
/// A line that does not parse is not a record of any path and stays. A file with nothing to
/// remove is not rewritten.
pub fn remove_paths(root: &Path, paths: &BTreeSet<String>) -> Result<()> {
    for (_, file) in session_files(root)? {
        let lines = read_lines(&file)?;
        let total = lines.len();
        let kept: Vec<String> = lines
            .into_iter()
            .filter_map(|(_, line)| match line {
                Line::Record(r) if paths.contains(&r.path) => None,
                Line::Record(r) => Some(serde_json::to_string(&r)),
                Line::Torn(text) => Some(Ok(text)),
            })
            .collect::<std::result::Result<_, _>>()
            .context("cannot serialise a batch record")?;
        if kept.len() == total {
            continue;
        }
        if kept.is_empty() {
            std::fs::remove_file(&file)
                .with_context(|| format!("cannot delete {}", file.display()))?;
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
        let c = chain(vec![rec("d/a.md", Blob::Absent, id("a1"), "s1", "t1")]);
        assert_eq!(
            judge(&c, &Blob::Absent, &id("a1"), &never),
            Verdict::Eligible
        );
    }

    #[test]
    fn add_now_close_chain_is_eligible_with_the_last_post() {
        let c = chain(vec![
            rec("d/a.md", Blob::Absent, id("a1"), "s1", "t1"),
            rec("d/a.md", id("a1"), id("a2"), "s2", "t2"),
            rec("d/a.md", id("a2"), id("a3"), "s1", "t3"),
        ]);
        assert_eq!(
            judge(&c, &Blob::Absent, &id("a3"), &never),
            Verdict::Eligible
        );
        // The working file at an earlier post of the chain is not the last post.
        let reason = stuck(judge(&c, &Blob::Absent, &id("a2"), &never));
        assert!(reason.contains("working file changed"), "{reason}");
    }

    #[test]
    fn a_working_blob_equal_to_head_is_done() {
        let c = chain(vec![rec("d/a.md", Blob::Absent, id("a1"), "s1", "t1")]);
        assert_eq!(judge(&c, &id("b9"), &id("b9"), &never), Verdict::Done);
    }

    #[test]
    fn an_unrecorded_edit_is_stuck_and_says_the_working_file_changed() {
        let c = chain(vec![rec("d/a.md", Blob::Absent, id("a1"), "s1", "t1")]);
        let reason = stuck(judge(&c, &Blob::Absent, &id("edited"), &never));
        assert!(reason.contains("working file changed"), "{reason}");
        assert!(reason.contains("last record"), "{reason}");
    }

    #[test]
    fn a_peer_commit_of_another_blob_is_stuck_and_says_head_changed() {
        let c = chain(vec![rec("d/a.md", Blob::Absent, id("a1"), "s1", "t1")]);
        // HEAD holds a version that is neither the recorded pre nor the working file.
        let reason = stuck(judge(&c, &id("peer"), &id("a1"), &never));
        assert!(reason.contains("HEAD holds another version"), "{reason}");
    }

    #[test]
    fn a_gap_in_the_chain_is_stuck() {
        let c = chain(vec![
            rec("d/a.md", Blob::Absent, id("a1"), "s1", "t1"),
            rec("d/a.md", id("zz"), id("a3"), "s1", "t2"),
        ]);
        let reason = stuck(judge(&c, &Blob::Absent, &id("a3"), &never));
        assert!(
            reason.contains("does not match the previous post"),
            "{reason}"
        );
    }

    #[test]
    fn a_held_session_in_the_chain_is_stuck_and_names_it() {
        let c = chain(vec![
            rec("d/a.md", Blob::Absent, id("a1"), "s1", "t1"),
            // A gap as well: the held session is named first, the order is fixed.
            rec("d/a.md", id("zz"), id("a3"), "abcdef0123456789", "t2"),
        ]);
        let held = |s: &str| s == "abcdef0123456789";
        let reason = stuck(judge(&c, &Blob::Absent, &id("a3"), &held));
        assert!(reason.contains("abcdef01"), "{reason}");
        assert!(
            !reason.contains("abcdef012"),
            "only the first 8 characters: {reason}"
        );
        assert!(reason.contains("publish hold"), "{reason}");
        // Without the hold the same chain is stuck on the gap.
        let reason = stuck(judge(&c, &Blob::Absent, &id("a3"), &never));
        assert!(reason.contains("previous post"), "{reason}");
    }

    #[test]
    fn a_deleted_pending_entry_is_stuck() {
        let c = chain(vec![rec("d/a.md", Blob::Absent, id("a1"), "s1", "t1")]);
        let reason = stuck(judge(&c, &Blob::Absent, &Blob::Absent, &never));
        assert!(reason.contains("deleted"), "{reason}");
    }

    #[test]
    fn a_chain_that_removes_a_path_is_eligible_when_the_file_is_gone() {
        // A move writes the old path with post Absent.
        let c = chain(vec![rec("d/old.md", id("o1"), Blob::Absent, "s1", "t1")]);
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
        let r = rec("d/a.md", Blob::Absent, id("abc123"), "s1", "t1");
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
        let a = rec("d/a.md", Blob::Absent, id("a1"), "s1", "t1");
        let b = rec("d/a.md", id("a1"), id("a2"), "s1", "t2");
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
        for bad in ["", "../x", "a/b", "."] {
            let r = rec("d/a.md", Blob::Absent, id("a1"), bad, "t1");
            assert!(record_write(root.path(), &r).is_err(), "{bad:?}");
        }
        assert!(!root.path().join(".codescout/state/x.jsonl").exists());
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
        let a = rec("d/a.md", Blob::Absent, id("a1"), "s1", "t1");
        let b = rec("d/b.md", Blob::Absent, id("b1"), "s1", "t2");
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
        let c = rec("d/c.md", Blob::Absent, id("c1"), "s1", "t3");
        record_write(root.path(), &c).unwrap();
        let set = read_records(root.path()).unwrap();
        assert_eq!(set.torn, vec![("s1.jsonl".to_string(), 3)]);
        assert_eq!(set.by_session["s1"], vec![a, b, c]);
    }

    #[test]
    fn a_torn_line_in_the_middle_is_listed_and_the_records_around_it_survive() {
        let root = scratch();
        let a = rec("d/a.md", Blob::Absent, id("a1"), "s1", "t1");
        let b = rec("d/b.md", Blob::Absent, id("b1"), "s1", "t2");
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
        let r1 = rec(
            "d/a.md",
            Blob::Absent,
            id("a1"),
            "s1",
            "2026-11-22T10:00:01Z",
        );
        let r2 = rec("d/a.md", id("a1"), id("a2"), "s2", "2026-11-22T10:00:02Z");
        let r3 = rec("d/a.md", id("a2"), id("a3"), "s1", "2026-11-22T10:00:03Z");
        let other = rec(
            "d/b.md",
            Blob::Absent,
            id("b1"),
            "s2",
            "2026-11-22T10:00:00Z",
        );
        // Written out of order across sessions, and two records with the same time in one file.
        let tie1 = rec(
            "d/c.md",
            Blob::Absent,
            id("c1"),
            "s2",
            "2026-11-22T10:00:09Z",
        );
        let tie2 = rec("d/c.md", id("c1"), id("c2"), "s2", "2026-11-22T10:00:09Z");
        for r in [&r1, &r3, &r2, &other, &tie1, &tie2] {
            record_write(root.path(), r).unwrap();
        }
        let set = read_records(root.path()).unwrap();
        let cs = chains(&set);
        assert_eq!(cs.len(), 3);
        let a = cs.iter().find(|c| c.path == "d/a.md").unwrap();
        assert_eq!(a.records, vec![r1, r2, r3]);
        let c = cs.iter().find(|c| c.path == "d/c.md").unwrap();
        assert_eq!(c.records, vec![tie1, tie2], "ties keep file order");
        assert_eq!(
            cs.iter().find(|c| c.path == "d/b.md").unwrap().records,
            vec![other]
        );
    }

    #[test]
    fn remove_paths_deletes_an_emptied_file_and_keeps_other_records() {
        let root = scratch();
        let s1a = rec("d/a.md", Blob::Absent, id("a1"), "s1", "t1");
        let s1b = rec("d/b.md", Blob::Absent, id("b1"), "s1", "t2");
        let s2a = rec("d/a.md", id("a1"), id("a2"), "s2", "t3");
        for r in [&s1a, &s1b, &s2a] {
            record_write(root.path(), r).unwrap();
        }
        // A torn line is not a record of any path: it stays.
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

        // Removing the last record deletes the last file only when nothing else is in it.
        let paths: BTreeSet<String> = ["d/b.md".to_string()].into();
        remove_paths(root.path(), &paths).unwrap();
        assert!(
            session_file(root.path(), "s1").exists(),
            "the torn line keeps the file"
        );
        // A path with no record changes nothing.
        let before = std::fs::read_to_string(session_file(root.path(), "s1")).unwrap();
        let none: BTreeSet<String> = ["nope".to_string()].into();
        remove_paths(root.path(), &none).unwrap();
        assert_eq!(
            std::fs::read_to_string(session_file(root.path(), "s1")).unwrap(),
            before
        );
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
        // An unborn branch holds nothing.
        assert_eq!(head_blob(root, "HEAD", "d/a.md").unwrap(), Blob::Absent);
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
}
