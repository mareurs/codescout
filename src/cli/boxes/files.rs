//! The files of an entry: the local files a box keeps beside its entries.
//!
//! A `.hidden/` folder of a box is never committed; the repository's `.gitignore` says so, and git
//! is the judge of whether it does.

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use super::batch::git;
use super::contract::{binds, evaluate};
use super::guard::BranchGuard;
use super::record::commit_line;
use super::write::Refusal;
use crate::librarian::derived::guard::{opt_in_is_uncommitted, opted_in, IGNORE_LINE};
use crate::librarian::lifecycle::collection::LoadedCollection;
use crate::librarian::lifecycle::entry::class_of;
use crate::librarian::lifecycle::file_contract::{self, hash_file_rel};
use crate::librarian::lifecycle::hashes;
use crate::librarian::lifecycle::layout::{FILES_DIR, HIDDEN_DIR};
use crate::librarian::lifecycle::schema::StatusClass;
use crate::memory::intent::boxes::LinkedWorktree;

/// The line that keeps the `.hidden/` folders of every box out of a commit.
const HIDDEN_LINE: &str = ".hidden/";

/// What the answer says when a call added [`HIDDEN_LINE`] to `.gitignore`.
pub(super) const HIDDEN_ADDED: &str =
    "added the line .hidden/ to .gitignore: the local files of a box are never committed";

/// What the note of [`HIDDEN_ADDED`] adds when `.gitignore` held changes that no commit has before
/// the append: the printed line commits the whole file by pathspec, so they ride along.
const GITIGNORE_DIRTY: &str = "warning: .gitignore also holds changes no commit has \
     (a peer's edit?), and its commit line takes them too: read git diff HEAD -- .gitignore first";

/// Whether git ignores the `.hidden/` folder of the collection at `collection_dir` (relative to
/// `root`). Git decides, so a pattern written another way (`**/.hidden`) counts; a git that cannot
/// run answers false.
pub(super) fn hidden_is_ignored(root: &Path, collection_dir: &str) -> bool {
    ignore_verdict(root, collection_dir).unwrap_or(false)
}

/// What `git check-ignore` says of a path below the `.hidden/` folder of `collection_dir`: ignored
/// or not, or why git gave no verdict (it could not start, or failed).
fn ignore_verdict(root: &Path, collection_dir: &str) -> Result<bool, String> {
    let dir = collection_dir.trim_matches('/');
    let probe = if dir.is_empty() {
        format!("{HIDDEN_LINE}probe")
    } else {
        format!("{dir}/{HIDDEN_LINE}probe")
    };
    let out = git(root)
        .args(["check-ignore", "-q", "--", &probe])
        .output()
        .map_err(|e| e.to_string())?;
    match out.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(format!(
            "git check-ignore failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )),
    }
}

/// Whether `bytes` already holds a line equal to `want` (ignoring surrounding ASCII whitespace),
/// without decoding unrelated non-UTF-8 lines.
fn has_line(bytes: &[u8], want: &str) -> bool {
    bytes
        .split(|&b| b == b'\n')
        .any(|line| line.trim_ascii() == want.as_bytes())
}

/// Make sure git ignores the `.hidden/` folder of the collection at `collection_dir`. `Ok(true)`:
/// the line `.hidden/` was appended to `<root>/.gitignore` (the file is created when absent, and a
/// newline goes first when it does not end in one); `Ok(false)`: git already ignores the folder, or
/// the file holds the line already (then another one would change nothing: something overrides it).
/// The line goes last, so it wins over a `!.hidden/` before it.
pub(super) fn ensure_hidden_ignored(root: &Path, collection_dir: &str) -> std::io::Result<bool> {
    if hidden_is_ignored(root, collection_dir) {
        return Ok(false);
    }
    let path = root.join(".gitignore");
    let existing = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    if has_line(&existing, HIDDEN_LINE) {
        return Ok(false);
    }
    append_line(&path, &existing, HIDDEN_LINE)?;
    Ok(true)
}

/// Append `line` to the file at `path`, whose bytes are `existing`, after a newline when it does not
/// end in one. Returns the bytes the file holds then. Append, never rewrite: a failed write cuts the
/// file back to what it was, and a peer's edit is not undone.
fn append_line(path: &Path, existing: &[u8], line: &str) -> std::io::Result<Vec<u8>> {
    let mut add = Vec::new();
    if !existing.is_empty() && !existing.ends_with(b"\n") {
        add.push(b'\n');
    }
    add.extend_from_slice(line.as_bytes());
    add.push(b'\n');
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    if let Err(e) = file.write_all(&add) {
        // A full disk can take half a line, which git would read as another rule.
        let _ = file.set_len(existing.len() as u64);
        return Err(e);
    }
    Ok([existing, &add].concat())
}

/// The line [`IGNORE_LINE`] that a make added to `<root>/.gitignore` ([`add_opt_in`]), with what it
/// takes to undo it. Both run under the project write lock, so no other box write rests on the line yet.
pub(super) struct OptIn {
    path: PathBuf,
    /// The length of the file before the line, `None` when there was no file.
    before: Option<u64>,
    after: Vec<u8>,
}

impl OptIn {
    /// What the answer says of the line.
    pub(super) const NOTE: &str = "added the line /.codescout/derived.db* to .gitignore: it opts \
         the repository in to the derived index, which every box write needs";

    /// Take the line out again, for a make that was refused and wrote nothing. A file that another
    /// writer changed since then is left as it is.
    pub(super) fn undo(self) {
        if !std::fs::read(&self.path).is_ok_and(|now| now == self.after) {
            return;
        }
        let _ = match self.before {
            Some(len) => std::fs::OpenOptions::new()
                .write(true)
                .open(&self.path)
                .and_then(|file| file.set_len(len)),
            None => std::fs::remove_file(&self.path),
        };
    }
}

/// Opt the repository at `root` in to the derived index, when it has not: append [`IGNORE_LINE`] to
/// its root `.gitignore`. `None` when there is nothing to undo: the repository had opted in, git
/// cannot tell, `root` is no repository, or the file cannot take the line (a link, which git does not
/// read, or a file system that refuses it). The `doc` door then refuses the write and names the line.
pub(super) fn add_opt_in(root: &Path) -> Option<OptIn> {
    if !matches!(opted_in(root), Ok(false)) || git2::Repository::open(root).is_err() {
        return None;
    }
    let path = root.join(".gitignore");
    let before = match std::fs::symlink_metadata(&path) {
        Ok(m) if m.is_file() => Some(std::fs::read(&path).ok()?),
        Ok(_) => return None,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return None,
    };
    let after = append_line(&path, before.as_deref().unwrap_or_default(), IGNORE_LINE).ok()?;
    Some(OptIn {
        path,
        before: before.map(|bytes| bytes.len() as u64),
        after,
    })
}

/// Whether [`add_opt_in`] can add the line: `<root>/.gitignore` is a file that takes a write, or is
/// not there.
pub(super) fn can_opt_in(root: &Path) -> bool {
    let path = root.join(".gitignore");
    git2::Repository::open(root).is_ok()
        && match std::fs::symlink_metadata(&path) {
            Ok(m) => m.is_file() && std::fs::OpenOptions::new().append(true).open(&path).is_ok(),
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        }
}

/// What the answer says of an opt-in line that an earlier call or the user added, and no commit has.
const OPT_IN_UNCOMMITTED: &str =
    "no commit has the line /.codescout/derived.db* of .gitignore yet, \
     and a clone needs it: the commit line takes .gitignore too";

/// Whether a call that printed the commit line of `.gitignore` takes changes no commit has with it:
/// `appended` is whether the call added the line `.hidden/`, and without that no line is printed.
/// Every path that prints the line asks this one check ([`gitignore_has_other_changes`]).
pub(super) fn gitignore_dirty(root: &Path, appended: bool) -> bool {
    appended && gitignore_has_other_changes(root)
}

/// Whether `<root>/.gitignore` holds more than its committed bytes and the lines that a box write
/// appends (`.hidden/` by [`ensure_hidden_ignored`], [`IGNORE_LINE`] by [`add_opt_in`]): a change no
/// commit has, which the printed pathspec commit of `.gitignore` takes along. A file `HEAD` lacks
/// counts as empty.
fn gitignore_has_other_changes(root: &Path) -> bool {
    let committed = git(root)
        .args(["show", "HEAD:./.gitignore"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| o.stdout)
        .unwrap_or_default();
    let mut expected = committed;
    let crlf_blob = expected.contains(&b'\r');
    if !expected.is_empty() && !expected.ends_with(b"\n") {
        expected.push(b'\n');
    }
    let now = std::fs::read(root.join(".gitignore")).unwrap_or_default();
    // The opt-in line goes first: the make adds it before its write, and `.hidden/` after it.
    if has_line(&now, IGNORE_LINE) && !has_line(&expected, IGNORE_LINE) {
        expected.extend_from_slice(IGNORE_LINE.as_bytes());
        expected.push(b'\n');
    }
    if has_line(&now, HIDDEN_LINE) && !has_line(&expected, HIDDEN_LINE) {
        expected.extend_from_slice(HIDDEN_LINE.as_bytes());
        expected.push(b'\n');
    }
    // A blob that holds CRLF is kept as it is by an auto eol mode, so there an eol-only edit is a
    // change `git add` takes, and the bytes are compared as they are.
    if crlf_blob {
        return now != expected;
    }
    // Compared as git would commit them (eol conversion and clean filters applied), so the CRLF of
    // a checkout under `core.autocrlf` or an eol attribute is no change.
    match (
        gitignore_blob_id(root, None),
        gitignore_blob_id(root, Some(expected)),
    ) {
        (Some(now), Some(expected)) => now != expected,
        _ => true,
    }
}

/// The id git gives `<root>/.gitignore` as a blob it would commit, from the working file or from
/// `bytes`: `git hash-object --path=.gitignore`, which writes nothing. `None` when git fails.
fn gitignore_blob_id(root: &Path, bytes: Option<Vec<u8>>) -> Option<String> {
    let mut cmd = git(root);
    cmd.args([
        "-c",
        "core.safecrlf=false",
        "hash-object",
        "--path=.gitignore",
    ])
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::null());
    if bytes.is_some() {
        cmd.arg("--stdin").stdin(std::process::Stdio::piped());
    } else {
        cmd.args(["--", ".gitignore"])
            .stdin(std::process::Stdio::null());
    }
    let mut child = cmd.spawn().ok()?;
    let stdin = bytes.as_ref().and_then(|_| child.stdin.take());
    // A scoped thread feeds stdin, so a full stdout pipe cannot stall the write, and the scope joins
    // it on every path.
    let out = std::thread::scope(|s| {
        let feeder = bytes
            .zip(stdin)
            .map(|(b, mut stdin)| s.spawn(move || stdin.write_all(&b)));
        let out = child.wait_with_output().ok();
        let fed = feeder.is_none_or(|f| matches!(f.join(), Ok(Ok(()))));
        out.filter(|_| fed)
    })?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The note of a call that appended the line `.hidden/` to `<root>/.gitignore`: [`HIDDEN_ADDED`],
/// and [`GITIGNORE_DIRTY`] after it when the file holds other changes no commit has.
fn hidden_added_note(root: &Path) -> String {
    hidden_added(gitignore_has_other_changes(root))
}

/// [`HIDDEN_ADDED`], with [`GITIGNORE_DIRTY`] after it when `dirty`.
pub(super) fn hidden_added(dirty: bool) -> String {
    if dirty {
        format!("{HIDDEN_ADDED}; {GITIGNORE_DIRTY}")
    } else {
        HIDDEN_ADDED.to_string()
    }
}

/// A file [`attach_step`] placed beside an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Attached {
    /// The file, repo-relative.
    pub rel: String,
    /// Below `.hidden/`: never committed.
    pub hidden: bool,
    /// The destination held these bytes already and, below `files/`, git tracks it: the commit line
    /// leaves it out. A destination that exists is never written, tracked or not.
    pub unchanged: bool,
}

/// The files `sources` name, checked before anything is written. A source is absolute, or relative
/// to the current folder, or to `root` when only there it exists (a repo-relative path given with
/// `--project`). Each is a regular file that can be read; a link to a file is its target. A missing
/// path, a folder, a link to a folder, and two sources of one file name with other bytes are
/// refused, naming them. A source given twice, or two of one name and the same bytes, is taken once.
pub(super) fn check_sources(root: &Path, sources: &[String]) -> Result<Vec<PathBuf>, Refusal> {
    let mut taken: Vec<(&str, PathBuf)> = Vec::new();
    for raw in sources {
        let (path, _) = resolve_source(root, raw);
        let cannot = |why: String| Refusal::new(format!("cannot attach {raw}: {why}"));
        let meta = std::fs::metadata(&path).map_err(|e| {
            cannot(if e.kind() == std::io::ErrorKind::NotFound {
                "no such file".to_string()
            } else {
                e.to_string()
            })
        })?;
        if meta.is_dir() {
            let link = std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink());
            return Err(cannot(format!(
                "it is {}; attach the files in it one by one",
                if link {
                    "a link to a folder"
                } else {
                    "a folder"
                }
            )));
        }
        if !meta.is_file() {
            return Err(cannot("it is not a regular file".to_string()));
        }
        std::fs::File::open(&path).map_err(|e| cannot(format!("it cannot be read ({e})")))?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| cannot("its file name is not UTF-8".to_string()))?;
        if name == hashes::HASH_FILE {
            return Err(cannot(format!(
                "the name {name} is reserved for the hashes of the hidden files; rename it"
            )));
        }
        if let Some((first, earlier)) = taken
            .iter()
            .find(|(_, p)| p.file_name().and_then(|n| n.to_str()) == Some(name))
        {
            if same_bytes(earlier, &path).map_err(|e| cannot(e.to_string()))? {
                continue;
            }
            return Err(Refusal {
                reason: format!(
                    "cannot attach {first} and {raw}: both are named {name}, and their bytes differ"
                ),
                hint: Some("rename one of them, then attach both".to_string()),
            });
        }
        taken.push((raw, path));
    }
    Ok(taken.into_iter().map(|(_, p)| p).collect())
}

/// Whether the files `a` and `b` hold the same bytes.
fn same_bytes(a: &Path, b: &Path) -> std::io::Result<bool> {
    if std::fs::metadata(a)?.len() != std::fs::metadata(b)?.len() {
        return Ok(false);
    }
    Ok(std::fs::read(a)? == std::fs::read(b)?)
}

/// Copy each of `sources` (checked by [`check_sources`]) to
/// `<collection_dir>/files/<entry_key>/<file name>`, or below `.hidden/` when `hidden`. A
/// destination that holds the same bytes is left as it is (`unchanged`); one with other bytes, or
/// one that is no regular file, refuses the call before any copy.
#[cfg(test)]
pub(super) fn attach(
    root: &Path,
    collection_dir: &str,
    entry_key: &str,
    sources: &[PathBuf],
    hidden: bool,
) -> Result<Vec<Attached>, Refusal> {
    let plan = plan_attach(root, collection_dir, entry_key, sources, hidden, &[])?;
    copy_planned(root, plan).map_err(|(r, _)| r)
}

/// Copy each file of `plan` ([`plan_attach`]) whose destination does not exist. A failed copy is refused,
/// naming the files copied before it, and says whether any was (`true`: something is written).
fn copy_planned(
    root: &Path,
    plan: Vec<(&PathBuf, Attached)>,
) -> Result<Vec<Attached>, (Refusal, bool)> {
    let mut copied: Vec<&str> = Vec::new();
    // A destination that exists holds the bytes already ([`plan_attach`] refused any other): it is
    // not written, whether or not git tracks it (`unchanged`), or a read-only source would refuse.
    for (src, a) in plan.iter().filter(|(_, a)| !root.join(&a.rel).exists()) {
        let dest = root.join(&a.rel);
        let done = dest
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::copy(src, &dest).map(|_| ()));
        if let Err(e) = done {
            let before = if copied.is_empty() {
                String::new()
            } else {
                format!(" (copied before it: {})", copied.join(", "))
            };
            return Err((
                Refusal::new(format!(
                    "cannot copy {} to {}: {e}{before}",
                    src.display(),
                    a.rel
                )),
                !copied.is_empty(),
            ));
        }
        copied.push(&a.rel);
    }
    Ok(plan.into_iter().map(|(_, a)| a).collect())
}

/// The read-only part of [`attach_step`]: the refusal it would give for a destination that holds other
/// bytes, is no regular file or cannot be read, with nothing copied. It depends on the folder and the
/// sources alone, so a verb that changes something else asks it first. `hashed` as in [`attach_step`].
pub(super) fn check_destinations(
    root: &Path,
    collection_dir: &str,
    entry_key: &str,
    sources: &[PathBuf],
    hidden: bool,
    hashed: &[String],
) -> Result<(), Refusal> {
    plan_attach(root, collection_dir, entry_key, sources, hidden, hashed).map(|_| ())
}

/// Whether a hidden attach of `sources` writes a hash line: a source is named in `hashed`, the hidden
/// files of the contract of the entry's kind ([`super::contract::hashed_names`]).
pub(super) fn hashes_any(sources: &[PathBuf], hashed: &[String]) -> bool {
    sources.iter().any(|s| {
        s.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| hashed.iter().any(|h| h == n))
    })
}

/// Whether `root` lies in a git repository. Where git cannot answer (no repository, no git) a file
/// is taken as held: it is then left alone, as it was before git was asked.
fn in_git_repo(root: &Path) -> bool {
    super::batch::git(root)
        .args(["rev-parse", "--git-dir"])
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Whether HEAD holds `rel` (relative to `root`, inside a repository) with the bytes and the mode of
/// the working copy, and the index holds no other version of it (a staged file is not committed, a
/// modified one is not unchanged, and a plain `git commit` would record another staged version). It
/// takes no index lock: nothing here refreshes the stat cache, so no `.git/index.lock` is taken (a
/// porcelain `git diff` does, and a peer's `git add` fails meanwhile). A repository with no commit
/// holds nothing, and a check that fails after git answered counts as changed (the safe side). Two
/// cases read as changed where the file is the same: a CRLF blob in HEAD under `autocrlf` or
/// `text=auto` (`hash-object` skips `safe.crlf`), and a `.gitattributes` deleted from the working
/// copy but still in the index.
fn head_holds_unchanged(root: &Path, rel: &str) -> bool {
    let git = || {
        let mut c = super::batch::git(root);
        c.env("GIT_LITERAL_PATHSPECS", "1");
        c
    };
    let out = |args: &[&str]| {
        git()
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
    };
    // The entry HEAD holds (`<mode> blob <id>\t<path>`) against the blob the working copy would
    // become (filters and EOL normalisation applied, as `git add` would) and its type and mode.
    let held = out(&["ls-tree", "HEAD", "--", rel]).and_then(|o| {
        let line = String::from_utf8(o.stdout).ok()?;
        let mut f = line.split_whitespace();
        Some((f.next()?.to_string(), f.nth(1)?.to_string()))
    });
    let wanted = out(&["hash-object", &format!("--path={rel}"), "--", rel]);
    let same_bytes = matches!(
        (&held, wanted),
        (Some((_, id)), Some(w)) if id.as_bytes() == w.stdout.trim_ascii_end()
    );
    let same_mode = held.is_some_and(|(mode, _)| {
        let exec_bit = out(&["config", "--type=bool", "core.fileMode"])
            .is_none_or(|o| o.stdout.trim_ascii() != b"false");
        let mode = if exec_bit || mode != "100755" {
            mode
        } else {
            "100644".to_string()
        };
        mode == working_mode(&root.join(rel), exec_bit)
    });
    // The index against HEAD: exit 0 only when it holds no other version.
    same_bytes
        && same_mode
        && git()
            .args(["diff-index", "--quiet", "--cached", "HEAD", "--", rel])
            .output()
            .is_ok_and(|o| o.status.code() == Some(0))
}

/// The git mode of the working file at `path`: 120000 for a symlink, 100755 or 100644 for a regular
/// file (the executable bit counts only when the repository tracks it, `exec_bit`). A file that
/// cannot be read has no mode.
fn working_mode(path: &Path, exec_bit: bool) -> &'static str {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return "";
    };
    if meta.file_type().is_symlink() {
        return "120000";
    }
    #[cfg(unix)]
    if exec_bit {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o100 != 0 {
            return "100755";
        }
    }
    let _ = exec_bit;
    "100644"
}

/// Where each of `sources` goes, read-only: the destination of every file (one per name) and
/// whether it holds the bytes already. `hashed` as in [`attach_step`].
fn plan_attach<'a>(
    root: &Path,
    collection_dir: &str,
    entry_key: &str,
    sources: &'a [PathBuf],
    hidden: bool,
    hashed: &[String],
) -> Result<Vec<(&'a PathBuf, Attached)>, Refusal> {
    let dir = collection_dir.trim_matches('/');
    let folder = format!(
        "{dir}{}{}/{entry_key}",
        if dir.is_empty() { "" } else { "/" },
        if hidden { HIDDEN_DIR } else { FILES_DIR }
    );
    let mut plan: Vec<(&PathBuf, Attached)> = Vec::new();
    // Asked once per call, and only when a file of these bytes is already there.
    let in_repo = std::cell::OnceCell::new();
    for src in sources {
        let name = src.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
            Refusal::new(format!(
                "cannot attach {}: it has no file name",
                src.display()
            ))
        })?;
        let rel = format!("{folder}/{name}");
        if plan.iter().any(|(_, a)| a.rel == rel) {
            continue;
        }
        let dest = root.join(&rel);
        let other = || {
            Refusal {
                reason: format!(
                    "{rel} exists and holds other bytes than {}; nothing is copied",
                    src.display()
                ),
                hint: Some(format!(
                    "to replace it, run rm -- {} and attach again; or attach the file under another name",
                    super::promote::quoted(&rel)
                )),
            }
        };
        let unchanged = match std::fs::symlink_metadata(&dest) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(Refusal::new(format!("cannot read {rel}: {e}"))),
            Ok(m) if m.is_file() => {
                if !same_bytes(&dest, src)
                    .map_err(|e| Refusal::new(format!("cannot read {rel}: {e}")))?
                {
                    return Err(other());
                }
                // `unchanged` only when git holds it: an untracked file of these bytes is not
                // written again (`copy_planned` skips an existing destination), but it is not
                // `unchanged` either, so that it counts among the files the commit line takes.
                hidden
                    || !*in_repo.get_or_init(|| in_git_repo(root))
                    || head_holds_unchanged(root, &rel)
            }
            Ok(_) => return Err(other()),
        };
        plan.push((
            src,
            Attached {
                rel,
                hidden,
                unchanged,
            },
        ));
    }
    if !hidden {
        refuse_ignored_attach(root, collection_dir, entry_key, sources)?;
    } else if hashes_any(sources, hashed) {
        // A corrupt hash file refuses the call here, before any copy: rewriting it would drop lines.
        read_hash_file(root, &hash_file_rel(collection_dir, entry_key)).map_err(|r| Refusal {
            reason: format!("{}; nothing is copied", r.reason),
            ..r
        })?;
        refuse_ignored_hash(root, collection_dir, entry_key)?;
    }
    Ok(plan)
}

/// [`refuse_ignored`] for the hash file a hidden attach commits beside the entry.
pub(super) fn refuse_ignored_hash(
    root: &Path,
    collection_dir: &str,
    entry_key: &str,
) -> Result<(), Refusal> {
    refuse_ignored(
        root,
        &[hash_file_rel(collection_dir, entry_key)],
        "a hidden attach commits the hashes of its files there",
        "nothing is written",
    )
}

/// The text of the hash file `rel` ([`file_contract::read_hash_file`]), the refusal of a file that
/// does not parse with the hint that fixes it.
pub(super) fn read_hash_file(root: &Path, rel: &str) -> Result<String, Refusal> {
    file_contract::read_hash_file(root, rel).map_err(|reason| {
        if reason.starts_with(&format!("{rel} is not a list of hashes (")) {
            Refusal {
                reason,
                hint: Some(format!(
                    "fix the line, or run rm -- {} and attach again",
                    super::promote::quoted(rel)
                )),
            }
        } else {
            Refusal::new(reason)
        }
    })
}

/// Write the line of each hidden file of `attached` that `hashed` names into the hash file of the
/// entry, once the files are copied, and give the hash file back as a committed file. `None` when
/// no such file is attached: no hash file is written.
fn write_hash_lines(
    root: &Path,
    collection_dir: &str,
    entry_key: &str,
    attached: &[Attached],
    hashed: &[String],
) -> Result<Option<Attached>, Refusal> {
    let name_of = |a: &Attached| a.rel.rsplit('/').next().unwrap_or(&a.rel).to_string();
    let lines: Vec<&Attached> = attached
        .iter()
        .filter(|a| a.hidden && hashed.contains(&name_of(a)))
        .collect();
    if lines.is_empty() {
        return Ok(None);
    }
    let rel = hash_file_rel(collection_dir, entry_key);
    let before = read_hash_file(root, &rel)?;
    let mut text = before.clone();
    for a in lines {
        let name = name_of(a);
        let bytes = std::fs::read(root.join(&a.rel))
            .map_err(|e| Refusal::new(format!("cannot read {} for its hash: {e}", a.rel)))?;
        text = hashes::with_line(&text, &name, &hashes::sha256_hex(&bytes))
            .map_err(|why| Refusal::new(format!("{rel}: {why}")))?;
    }
    let dest = root.join(&rel);
    let same = dest.exists() && hashes::parse(&before) == hashes::parse(&text);
    if !same {
        dest.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&dest, &text))
            .map_err(|e| Refusal::new(format!("cannot write {rel}: {e}")))?;
    }
    let unchanged = same && (!in_git_repo(root) || head_holds_unchanged(root, &rel));
    Ok(Some(Attached {
        rel,
        hidden: false,
        unchanged,
    }))
}

/// The hash lines the target entry of a `promote` holds, planned before anything is filed and applied
/// ([`apply_hash_plan`]) after the files moved.
pub(super) struct HashPlan {
    lines: std::collections::BTreeMap<String, String>,
}

/// Plan the hash file of the entry `promote` files in the collection `target_dir`, from the contract of
/// the target kind (`hashed`, the hidden names it lists): a fresh line, from the bytes in `planned`, for
/// each hidden file the entry brings that the contract lists, unless the source hash file records other
/// bytes for it (refused, naming `source`, the box and key of the source entry, in the remedy); the line
/// of the source hash file
/// (`source_hash_rel`) for a listed name whose file is not on this clone; no other line. The source
/// hash file is read and parsed ([`read_hash_file`]), and a target hash file that git ignores is
/// refused ([`refuse_ignored_hash`]) when lines would be written. Writes nothing.
pub(super) fn plan_moved_hashes(
    root: &Path,
    target_dir: &str,
    source_hash_rel: &str,
    source: (&str, &str),
    hashed: &[String],
    planned: &[file_contract::PlannedFile],
) -> Result<HashPlan, Refusal> {
    let (source_box, source_key) = source;
    // `read_hash_file` refused text that does not parse: the parse below cannot fail.
    let old = hashes::parse(&read_hash_file(root, source_hash_rel)?).unwrap_or_default();
    // A hidden file whose bytes are not the ones the source hash file recorded is the evidence the hash
    // rule keeps: promote does not bless it again.
    let mut lines = std::collections::BTreeMap::new();
    for name in hashed {
        if let Some(f) = planned.iter().find(|f| f.hidden && f.name == *name) {
            let now = hashes::sha256_hex(&f.bytes);
            if let Some(was) = old.get(name).filter(|was| **was != now) {
                return Err(Refusal {
                    reason: format!(
                        "{name}: its hash {} is not the {} that {source_hash_rel} records",
                        &now[..12],
                        &was[..12.min(was.len())]
                    ),
                    hint: Some(format!(
                        "restore the file, or attach it again with `codescout box {source_box} edit {source_key} --attach {name} --hidden`"
                    )),
                });
            }
            lines.insert(name.clone(), now);
        } else if let Some(hex) = old.get(name) {
            lines.insert(name.clone(), hex.clone());
        }
    }
    if !lines.is_empty() {
        refuse_ignored_hash(root, target_dir, ANY_KEY)?;
    }
    Ok(HashPlan { lines })
}

/// Set the hash file of the entry `entry_key` of `collection_dir` to `plan`: written, or removed when
/// the plan has no line. Only an error of the file system is left.
pub(super) fn apply_hash_plan(
    root: &Path,
    collection_dir: &str,
    entry_key: &str,
    plan: &HashPlan,
) -> Result<(), Refusal> {
    let rel = hash_file_rel(collection_dir, entry_key);
    let dest = root.join(&rel);
    if plan.lines.is_empty() {
        if dest.exists() {
            std::fs::remove_file(&dest)
                .map_err(|e| Refusal::new(format!("cannot remove {rel}: {e}")))?;
        }
        return Ok(());
    }
    let same = std::fs::read_to_string(&dest)
        .ok()
        .and_then(|text| hashes::parse(&text).ok())
        .is_some_and(|lines| lines == plan.lines);
    if same {
        return Ok(());
    }
    dest.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&dest, hashes::render(&plan.lines)))
        .map_err(|e| Refusal::new(format!("cannot write {rel}: {e}")))
}

/// The stand-in key of a destination checked before the entry has its key (`add`, `promote`): an
/// ignore rule names a file name or a folder, not the key of one entry.
pub(super) const ANY_KEY: &str = "<entry-key>";

/// Refuse committed files that git ignores at their destination `dests` (repo-relative paths below
/// `files/`): `git add` would refuse them, and a commit that forces them in overrides the
/// repository's rule without a word. `git check-ignore -v` names the rule of each; a path git
/// tracks already is not ignored. A git that cannot run gives no refusal: the printed git line
/// then says what fails. The refusal offers `instead` and ends with `nothing`.
pub(super) fn refuse_ignored(
    root: &Path,
    dests: &[String],
    instead: &str,
    nothing: &str,
) -> Result<(), Refusal> {
    if dests.is_empty() {
        return Ok(());
    }
    let run = git(root)
        .args(["check-ignore", "-v", "-z", "--stdin"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .and_then(|mut child| {
            let input = child.stdin.take();
            // The paths go in from a thread while `wait_with_output` reads the answer: written
            // first, a long list fills both pipes and git and this process wait on each other.
            std::thread::scope(|s| {
                let writer = s.spawn(move || -> std::io::Result<()> {
                    if let Some(mut input) = input {
                        for d in dests {
                            input.write_all(d.as_bytes())?;
                            input.write_all(b"\0")?;
                        }
                    }
                    Ok(())
                });
                let out = child.wait_with_output();
                let wrote = writer
                    .join()
                    .unwrap_or_else(|_| Err(std::io::Error::other("the writer panicked")));
                wrote.and(out)
            })
        });
    let Ok(out) = run else {
        return Ok(());
    };
    if out.status.code() != Some(0) {
        return Ok(());
    }
    // `-v -z`: source, line number, pattern and path, each ended by a NUL. `-v` also prints a path
    // whose last matching rule is a `!` negation, which git does not ignore.
    let text = String::from_utf8_lossy(&out.stdout);
    let fields: Vec<&str> = text.split('\0').collect();
    let named: Vec<String> = fields
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|[_, _, pattern, _]| !pattern.starts_with('!'))
        .map(|[source, line, pattern, path]| format!("{path} ({source}:{line}:{pattern})"))
        .collect();
    if named.is_empty() {
        return Ok(());
    }
    Err(Refusal {
        reason: format!(
            "git ignores {}, so a committed file cannot go there; {nothing}",
            named.join(", ")
        ),
        hint: Some(format!("{instead}, or change that ignore rule")),
    })
}

/// [`refuse_ignored`] for `--attach` without `--hidden`: the destination of each of `sources` in
/// `<collection_dir>/files/<entry_key>/`.
pub(super) fn refuse_ignored_attach(
    root: &Path,
    collection_dir: &str,
    entry_key: &str,
    sources: &[PathBuf],
) -> Result<(), Refusal> {
    let dir = collection_dir.trim_matches('/');
    let dests: Vec<String> = sources
        .iter()
        .filter_map(|s| s.file_name().and_then(|n| n.to_str()))
        .map(|name| {
            format!(
                "{dir}{}{FILES_DIR}/{entry_key}/{name}",
                if dir.is_empty() { "" } else { "/" }
            )
        })
        .collect();
    refuse_ignored(
        root,
        &dests,
        "attach it with --hidden to keep it on this machine only",
        "nothing is written",
    )
}

/// One line per attached file: `attached: <rel> (committed)` or `(hidden)`, and `(unchanged)`
/// after it when the destination held the bytes already.
pub(super) fn attach_lines(attached: &[Attached]) -> Vec<String> {
    attached
        .iter()
        .map(|a| {
            format!(
                "attached: {} ({}){}",
                a.rel,
                if a.hidden { "hidden" } else { "committed" },
                if a.unchanged { " (unchanged)" } else { "" }
            )
        })
        .collect()
}

/// Make git ignore the `.hidden/` folder of the collection at `collection_dir`
/// ([`ensure_hidden_ignored`]): whether `.gitignore` gained the line, and the note that says what
/// happened (none when git ignored the folder already). A failure is a note.
pub(super) fn ignore_hidden(root: &Path, collection_dir: &str) -> (bool, Option<String>) {
    match ensure_hidden_ignored(root, collection_dir) {
        // A `.gitignore` in a subfolder can override the line of the root one.
        Ok(true) if hidden_is_ignored(root, collection_dir) => (true, Some(hidden_added_note(root))),
        Ok(true) => (
            true,
            Some(format!(
                "added the line .hidden/ to .gitignore, but git still does not ignore {collection_dir}/.hidden/: {}{}",
                // Git never reads a `.gitignore` that is a link, so the line went to its target.
                if gitignore_is_link(root) {
                    "the .gitignore is a link, which git does not read; the line went to its target"
                } else {
                    "a .gitignore in a subfolder overrides it"
                },
                if gitignore_dirty(root, true) {
                    format!("; {GITIGNORE_DIRTY}")
                } else {
                    String::new()
                }
            )),
        ),
        Ok(false) => (false, None),
        Err(e) => (
            false,
            Some(format!(
                "could not add the line .hidden/ to .gitignore ({e}); add it, or the local files of a box can be committed"
            )),
        ),
    }
}

/// Name the local write locks Git would stage through a broad add. The write lock puts them in the
/// repository's `info/exclude` ([`crate::memory::ignore_local_files`]), so this speaks only where that
/// file cannot be written.
pub(super) fn untracked_write_locks_note(root: &Path) -> Option<String> {
    let output = git(root)
        .args(["ls-files", "-z", "--others", "--exclude-standard", "--"])
        .args(crate::memory::LOCK_IGNORES)
        .output()
        .ok()?;
    if !output.status.success() || output.stdout.is_empty() {
        return None;
    }
    let paths = String::from_utf8_lossy(&output.stdout)
        .trim_end_matches('\0')
        .replace('\0', ", ");
    Some(format!(
        "Git lists local CodeScout lock files as untracked: {paths}. Stage the collection paths explicitly so the locks stay local."
    ))
}

/// The two lines a make adds to `.gitignore`, once the box is written: `.hidden/`
/// ([`ignore_hidden`]), and the opt-in line, which `opt_in` says was added before the write. Whether the
/// commit of the box takes the file (it gained a line, or holds an opt-in line that no commit has), and
/// the one note that says so.
pub(super) fn gitignore_lines(
    root: &Path,
    collection_dir: &str,
    opt_in: bool,
) -> (bool, Option<String>) {
    let (hidden, note) = ignore_hidden(root, collection_dir);
    let mut said = if opt_in {
        OptIn::NOTE.to_string()
    } else if !hidden && opt_in_is_uncommitted(root) {
        OPT_IN_UNCOMMITTED.to_string()
    } else {
        return (hidden, note);
    };
    match note {
        Some(note) => said = format!("{said}; {note}"),
        None if gitignore_has_other_changes(root) => said = format!("{said}; {GITIGNORE_DIRTY}"),
        None => {}
    }
    (true, Some(said))
}

/// Whether `<root>/.gitignore` is a link, which git does not read.
fn gitignore_is_link(root: &Path) -> bool {
    std::fs::symlink_metadata(root.join(".gitignore")).is_ok_and(|m| m.file_type().is_symlink())
}

/// The refusal of `--attach --hidden` in the linked worktree `wt`: a local file lives in one
/// checkout, and git deletes the worktree's files with it.
pub(super) fn hidden_in_worktree(key: &str, verb: &str, wt: &LinkedWorktree) -> Refusal {
    let slash = crate::util::fs::to_forward_slash;
    let (checkout, main) = (slash(&wt.checkout), slash(&wt.main));
    Refusal {
        reason: format!(
            "`--attach --hidden` keeps a file on this machine only, and the checkout {checkout} is \
             a linked worktree of the main checkout {main}: git deletes the worktree's local files \
             with it"
        ),
        hint: Some(format!(
            "run it in the main checkout: codescout box --project {main} {key} {verb} … --attach F \
             --hidden; without --hidden the file is committed on this branch"
        )),
    }
}

/// What a refusal says when this call added the line `.hidden/` to `.gitignore`.
const GITIGNORE_STAYS: &str = "this call added the line .hidden/ to .gitignore; it stays there";

/// `r`, a refusal that follows [`prepare_hidden`] in the box `key`: when that call appended the line
/// (`added`) the hint says so and prints the git line that commits `.gitignore`, because the next
/// call finds the line and says nothing of it.
pub(super) fn with_gitignore_note(
    r: Refusal,
    key: &str,
    added: bool,
    dirty: bool,
    guard: &BranchGuard<'_>,
) -> Refusal {
    if !added {
        return r;
    }
    let mut hint = r.hint.unwrap_or_default();
    if !hint.contains(GITIGNORE_STAYS) {
        if !hint.is_empty() {
            hint.push('\n');
        }
        hint.push_str(GITIGNORE_STAYS);
    }
    // The warning says to read the diff first, so it stands before the line it warns about.
    if dirty {
        hint.push('\n');
        hint.push_str(GITIGNORE_DIRTY);
    }
    guard.carries(".gitignore");
    let line = guard.commit_line(key, "ignore", ".hidden/", &[".gitignore"]);
    hint.push('\n');
    hint.push_str(&line.unwrap_or_else(|why| why));
    Refusal {
        reason: r.reason,
        hint: Some(hint),
    }
}

/// Failure of [`prepare_hidden`] / [`prepare_hidden_for`]: the refusal, plus whether this call
/// appended `.hidden/` to `.gitignore` before failing (so callers can record `.gitignore` and
/// print its commit line).
#[derive(Debug)]
pub(super) struct HiddenError {
    pub refusal: Refusal,
    pub gitignore_changed: bool,
}

/// The read-only check before [`prepare_hidden`]: refuses when git cannot run, when `.gitignore`
/// is a symlink or directory or cannot be read/opened for append, or when real `git check-ignore`
/// on a scratch copy shows that appending `.hidden/` to the root `.gitignore` would still leave
/// `<collection_dir>/.hidden/` unignored. Writes nothing to `root`, so a later entry refusal
/// leaves `.gitignore` untouched.
pub(super) fn check_hidden(root: &Path, collection_dir: &str) -> Result<(), Refusal> {
    check_hidden_for(
        root,
        collection_dir,
        "`--hidden` keeps a file out of git",
        "attach without --hidden to commit the file",
        "nothing is filed",
    )
}

/// Read-only counterpart of [`prepare_hidden_for`].
fn check_hidden_for(
    root: &Path,
    collection_dir: &str,
    keeps: &str,
    instead: &str,
    nothing: &str,
) -> Result<(), Refusal> {
    let dir = collection_dir.trim_matches('/');
    let folder = if dir.is_empty() {
        HIDDEN_LINE.to_string()
    } else {
        format!("{dir}/{HIDDEN_LINE}")
    };
    match ignore_verdict(root, collection_dir) {
        Ok(true) => return Ok(()),
        Err(why) => {
            return Err(Refusal {
                reason: format!(
                    "{keeps}, and git would not ignore {folder}: git could not be run ({why}); {nothing}"
                ),
                hint: Some(format!("run it where git works, or {instead}")),
            });
        }
        Ok(false) => {}
    }
    let path = root.join(".gitignore");
    let existing = match std::fs::symlink_metadata(&path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(Refusal {
                reason: format!(
                    "{keeps}, and git would not ignore {folder}: .gitignore is a link, which git does not read; {nothing}"
                ),
                hint: Some(format!(
                    "replace the link with a regular .gitignore, or {instead}"
                )),
            });
        }
        Ok(meta) if meta.is_dir() => {
            return Err(Refusal {
                reason: format!(
                    "{keeps}, and the line .hidden/ could not be added to .gitignore: .gitignore is a directory; {nothing}"
                ),
                hint: Some(format!("remove or rename that directory, or {instead}")),
            });
        }
        Ok(_) => {
            let bytes = std::fs::read(&path).map_err(|e| Refusal {
                reason: format!(
                    "{keeps}, and the line .hidden/ could not be added to .gitignore: {e}; {nothing}"
                ),
                hint: Some(format!("make .gitignore writable, or {instead}")),
            })?;
            // Check write permission without creating or modifying `.gitignore`.
            if let Err(e) = std::fs::OpenOptions::new().append(true).open(&path) {
                return Err(Refusal {
                    reason: format!(
                        "{keeps}, and the line .hidden/ could not be added to .gitignore: {e}; {nothing}"
                    ),
                    hint: Some(format!("make .gitignore writable, or {instead}")),
                });
            }
            Some(bytes)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            check_dir_writable(root, keeps, instead, nothing)?;
            None
        }
        Err(e) => {
            return Err(Refusal {
                reason: format!(
                    "{keeps}, and the line .hidden/ could not be added to .gitignore: {e}; {nothing}"
                ),
                hint: Some(format!("make .gitignore writable, or {instead}")),
            });
        }
    };
    if existing
        .as_deref()
        .is_some_and(|text| has_line(text, HIDDEN_LINE))
    {
        // `.gitignore` already holds `.hidden/`, yet `ignore_verdict` above said not ignored.
        return Err(Refusal {
            reason: format!(
                "{keeps}, and git would not ignore {folder}: {}; {nothing}",
                override_cause(root, root, dir)
            ),
            hint: Some(format!("remove that override, or {instead}")),
        });
    }
    match scratch_override_after_append(root, dir, existing.as_deref()) {
        Ok(None) => Ok(()),
        Ok(Some(cause)) => Err(Refusal {
            reason: format!("{keeps}, and git would not ignore {folder}: {cause}; {nothing}"),
            hint: Some(format!("remove that override, or {instead}")),
        }),
        Err(why) => Err(Refusal {
            reason: format!(
                "{keeps}, and git would not ignore {folder}: git could not be run ({why}); {nothing}"
            ),
            hint: Some(format!("run it where git works, or {instead}")),
        }),
    }
}

/// On Unix, check that `root` is writable when `.gitignore` does not exist yet, without creating
/// any file.
fn check_dir_writable(
    root: &Path,
    keeps: &str,
    instead: &str,
    nothing: &str,
) -> Result<(), Refusal> {
    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        if let Ok(c_root) = CString::new(root.as_os_str().as_bytes()) {
            // SAFETY: `c_root` is a valid NUL-terminated path passed to POSIX `access(2)`.
            if unsafe { libc::access(c_root.as_ptr(), libc::W_OK | libc::X_OK) } != 0 {
                let e = std::io::Error::last_os_error();
                return Err(Refusal {
                    reason: format!(
                        "{keeps}, and the line .hidden/ could not be added to .gitignore: {e}; {nothing}"
                    ),
                    hint: Some(format!("make .gitignore writable, or {instead}")),
                });
            }
        }
    }
    #[cfg(not(unix))]
    let _ = (root, keeps, instead, nothing);
    Ok(())
}

/// Evaluate whether appending `.hidden/` to `<root>/.gitignore` makes git ignore `<dir>/.hidden/`
/// by copying the ignore chain (`.git/info/exclude`, relevant git config, and every ancestor
/// `.gitignore` plus `<dir>/.hidden/.gitignore`) into a scratch git repository and running real
/// `git check-ignore`. Returns `Ok(None)` when ignored, `Ok(Some(cause))` when still unignored.
fn scratch_override_after_append(
    root: &Path,
    dir: &str,
    existing: Option<&[u8]>,
) -> Result<Option<String>, String> {
    let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
    let init = git(scratch.path())
        .args(["init", "-q"])
        .output()
        .map_err(|e| e.to_string())?;
    if !init.status.success() {
        return Err(format!(
            "git init failed: {}",
            String::from_utf8_lossy(&init.stderr).trim()
        ));
    }
    // Forward repository ignore settings so scratch matches `root`'s git evaluation exactly.
    for (key, typed) in [("core.excludesFile", true), ("core.ignoreCase", false)] {
        let mut cmd = git(root);
        cmd.arg("config");
        if typed {
            cmd.arg("--type=path");
        }
        if let Ok(out) = cmd.args(["--get", key]).output() {
            if out.status.success() {
                let val = String::from_utf8_lossy(&out.stdout)
                    .trim_end_matches(&['\r', '\n'][..])
                    .to_string();
                let _ = git(scratch.path()).args(["config", key, &val]).output();
            }
        }
    }
    // Copy `.git/info/exclude` (works for both main checkouts and linked worktrees).
    if let Ok(out) = git(root)
        .args(["rev-parse", "--git-path", "info/exclude"])
        .output()
    {
        if out.status.success() {
            let rel = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !rel.is_empty() {
                let src = if Path::new(&rel).is_absolute() {
                    PathBuf::from(&rel)
                } else {
                    root.join(&rel)
                };
                if let Ok(bytes) = std::fs::read(&src) {
                    let dst = scratch.path().join(".git/info/exclude");
                    if let Some(parent) = dst.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let _ = std::fs::write(&dst, bytes);
                }
            }
        }
    }
    // Write root `.gitignore` with `.hidden/` appended, preserving raw bytes (including non-UTF-8).
    let mut root_ignore = existing.unwrap_or_default().to_vec();
    if !root_ignore.is_empty() && !root_ignore.ends_with(b"\n") {
        root_ignore.push(b'\n');
    }
    root_ignore.extend_from_slice(HIDDEN_LINE.as_bytes());
    root_ignore.push(b'\n');
    std::fs::write(scratch.path().join(".gitignore"), &root_ignore).map_err(|e| e.to_string())?;
    // Copy every non-symlink `.gitignore` along the ancestor chain from `root` to `<dir>/.hidden/`.
    let mut prefix = PathBuf::new();
    for part in dir
        .split('/')
        .filter(|p| !p.is_empty())
        .chain(std::iter::once(HIDDEN_DIR))
    {
        prefix.push(part);
        let src = root.join(&prefix).join(".gitignore");
        if std::fs::symlink_metadata(&src).is_ok_and(|m| !m.file_type().is_symlink() && m.is_file())
        {
            if let Ok(bytes) = std::fs::read(&src) {
                let dst_dir = scratch.path().join(&prefix);
                let _ = std::fs::create_dir_all(&dst_dir);
                let _ = std::fs::write(dst_dir.join(".gitignore"), bytes);
            }
        }
    }
    match ignore_verdict(scratch.path(), dir)? {
        true => Ok(None),
        false => Ok(Some(override_cause(scratch.path(), root, dir))),
    }
}

/// Why git did not ignore `<dir>/.hidden/` in `eval_root` (either the real checkout or a scratch
/// copy): asks `git check-ignore -v` first so wildcard negations like `!*` name the exact file and
/// rule, then falls back to [`override_of`].
fn override_cause(eval_root: &Path, real_root: &Path, dir: &str) -> String {
    let probe = if dir.is_empty() {
        format!("{HIDDEN_LINE}probe")
    } else {
        format!("{dir}/{HIDDEN_LINE}probe")
    };
    if let Ok(out) = git(eval_root)
        .args(["check-ignore", "-v", "-z", "--stdin"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .and_then(|mut child| {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(probe.as_bytes());
                let _ = stdin.write_all(b"\0");
            }
            child.wait_with_output()
        })
    {
        if out.status.code() == Some(0) {
            let text = String::from_utf8_lossy(&out.stdout);
            let fields: Vec<&str> = text.split('\0').collect();
            if let Some([source, line, pattern, _]) = fields.as_chunks::<4>().0.first() {
                if pattern.starts_with('!') {
                    return format!(
                        "{source}:{line} has `{pattern}`, which overrides the line .hidden/"
                    );
                }
            }
        }
    }
    override_of(real_root, dir)
}

/// With `--hidden`, once entry checks pass (and no entry file was modified yet): make git ignore
/// the `.hidden/` folder of the box at `collection_dir` ([`ensure_hidden_ignored`]), then ask git
/// again. `Ok(true)` when this call added the line to `.gitignore`.
pub(super) fn prepare_hidden(root: &Path, collection_dir: &str) -> Result<bool, HiddenError> {
    prepare_hidden_for(
        root,
        collection_dir,
        "`--hidden` keeps a file out of git",
        "attach without --hidden to commit the file",
        "nothing is filed",
    )
}

/// [`prepare_hidden`] called AFTER an entry was already written or filed: its refusal wording says
/// `no hidden file is copied` instead of `nothing is filed` so it never contradicts the entry write.
pub(super) fn prepare_hidden_after_write(
    root: &Path,
    collection_dir: &str,
) -> Result<bool, HiddenError> {
    prepare_hidden_for(
        root,
        collection_dir,
        "`--hidden` keeps a file out of git",
        "attach without --hidden to commit the file",
        "no hidden file is copied",
    )
}

/// [`prepare_hidden`] for a verb whose refusal starts with `keeps` (why the folder must be ignored),
/// whose remedy offers `instead` (the way that needs no ignored folder) and which ends with
/// `nothing` (what the refusal left undone: `nothing is filed` or `no hidden file is copied`).
pub(super) fn prepare_hidden_for(
    root: &Path,
    collection_dir: &str,
    keeps: &str,
    instead: &str,
    nothing: &str,
) -> Result<bool, HiddenError> {
    let dir = collection_dir.trim_matches('/');
    let folder = if dir.is_empty() {
        HIDDEN_LINE.to_string()
    } else {
        format!("{dir}/{HIDDEN_LINE}")
    };
    let appended = ensure_hidden_ignored(root, collection_dir).map_err(|e| HiddenError {
        refusal: Refusal {
            reason: format!(
                "{keeps}, and the line .hidden/ could not be added to .gitignore: {e}; {nothing}"
            ),
            hint: Some(format!("make .gitignore writable, or {instead}")),
        },
        gitignore_changed: false,
    })?;
    let (cause, remedy) = match ignore_verdict(root, collection_dir) {
        Ok(true) => return Ok(appended),
        Ok(false) if gitignore_is_link(root) => (
            ".gitignore is a link, which git does not read".to_string(),
            "replace the link with a regular .gitignore",
        ),
        Ok(false) => (override_cause(root, root, dir), "remove that override"),
        Err(why) => (
            format!("git could not be run ({why})"),
            "run it where git works",
        ),
    };
    let mut hint = format!("{remedy}, or {instead}");
    if appended {
        hint.push('\n');
        hint.push_str(GITIGNORE_STAYS);
    }
    Err(HiddenError {
        refusal: Refusal {
            reason: format!("{keeps}, and git would not ignore {folder}: {cause}; {nothing}"),
            hint: Some(hint),
        },
        gitignore_changed: appended,
    })
}

/// What overrides the line `.hidden/` for the box folder `dir`: the `.gitignore` that has a `!` line
/// naming `.hidden` ([`negation_of`]), or the other places an override can come from.
fn override_of(root: &Path, dir: &str) -> String {
    match negation_of(root, dir) {
        Some(rel) => format!("{rel} has a `!` line for .hidden, which overrides the line .hidden/"),
        None => "a .gitignore in a subfolder, or .git/info/exclude, overrides the line .hidden/"
            .to_string(),
    }
}

/// The `.gitignore` nearest to the box folder `dir`, on the way from the root, that has a `!` line
/// naming `.hidden`.
fn negation_of(root: &Path, dir: &str) -> Option<String> {
    let mut at = String::new();
    let mut found = None;
    for part in std::iter::once("").chain(dir.split('/').filter(|p| !p.is_empty())) {
        if !part.is_empty() {
            if !at.is_empty() {
                at.push('/');
            }
            at.push_str(part);
        }
        let rel = if at.is_empty() {
            ".gitignore".to_string()
        } else {
            format!("{at}/.gitignore")
        };
        let negates = std::fs::read_to_string(root.join(&rel)).is_ok_and(|text| {
            text.lines().any(|l| {
                let l = l.trim();
                l.starts_with('!') && l.contains(".hidden")
            })
        });
        if negates {
            found = Some(rel);
        }
    }
    found
}

/// Where the source `raw` is read from: absolute as given, else relative to the current folder,
/// or to `root` when only there it exists (`true`).
fn resolve_source(root: &Path, raw: &str) -> (PathBuf, bool) {
    let given = Path::new(raw);
    if given.is_absolute() {
        return (given.to_path_buf(), false);
    }
    let exists = |p: &Path| std::fs::symlink_metadata(p).is_ok();
    match std::env::current_dir() {
        Ok(cwd) if exists(&cwd.join(given)) || !exists(&root.join(given)) => {
            (cwd.join(given), false)
        }
        _ => (root.join(given), true),
    }
}

/// One note for each relative source that [`check_sources`] read from `root` and not from the
/// current folder, saying how it understood the path.
pub(super) fn root_relative_notes(root: &Path, sources: &[String]) -> Vec<String> {
    let mut notes: Vec<String> = Vec::new();
    for raw in sources {
        let (path, from_root) = resolve_source(root, raw);
        let note = format!(
            "understood {raw} as {} (relative to the project root)",
            crate::util::fs::to_forward_slash(&path)
        );
        if from_root && !notes.contains(&note) {
            notes.push(note);
        }
    }
    notes
}

/// One file of an entry, as `show` lists it.
pub(super) struct EntryFile {
    /// The path relative to the box folder: `files/<entry>/a.pdf` or `.hidden/<entry>/a.pdf`.
    pub rel: String,
    pub bytes: u64,
    /// Below `.hidden/` (never committed), not below `files/`.
    pub hidden: bool,
    /// Below `files/` and ignored by git (a `__pycache__/` file): a clone will not have it.
    pub ignored: bool,
}

impl EntryFile {
    /// How `show` labels the file.
    fn state(&self) -> &'static str {
        if self.hidden {
            "hidden"
        } else if self.ignored {
            "ignored"
        } else {
            "committed"
        }
    }
}

/// The repo-relative `paths` that git ignores; a git that cannot run ignores none.
fn git_ignored(root: &Path, paths: &[String]) -> HashSet<String> {
    use std::process::Stdio;
    if paths.is_empty() {
        return HashSet::new();
    }
    let Ok(mut child) = git(root)
        .args(["check-ignore", "--stdin", "-z"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return HashSet::new();
    };
    let input = paths.join("\0");
    let mut stdin = child.stdin.take();
    // A writer thread keeps a long list from filling the pipe while the output is read.
    let writer = std::thread::spawn(move || {
        if let Some(s) = stdin.as_mut() {
            let _ = s.write_all(input.as_bytes());
        }
    });
    let out = child.wait_with_output();
    let _ = writer.join();
    out.map(|o| {
        String::from_utf8_lossy(&o.stdout)
            .split('\0')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default()
}

/// A file found by [`walk_files`].
pub(super) struct Walked {
    pub(super) path: PathBuf,
    /// The size of the file, or of the target when it is a link.
    bytes: u64,
    /// The directory entry is a link (to a file).
    link: bool,
}

/// The files below `top`: a link to a file is a file of its own name and the size of its target; a
/// folder, a link to a folder and a link that does not resolve are skipped, so a link loop is never
/// followed. A folder that cannot be read is skipped. The order is the walk's.
pub(super) fn walk_files(top: PathBuf) -> Vec<Walked> {
    let (mut out, mut dirs) = (Vec::new(), vec![top]);
    while let Some(path) = dirs.pop() {
        let Ok(read) = std::fs::read_dir(&path) else {
            continue;
        };
        for e in read.flatten() {
            let p = e.path();
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_dir() {
                dirs.push(p);
                continue;
            }
            let Ok(meta) = std::fs::metadata(&p) else {
                continue;
            };
            if meta.is_file() {
                out.push(Walked {
                    path: p,
                    bytes: meta.len(),
                    link: kind.is_symlink(),
                });
            }
        }
    }
    out
}

/// The files of the entry `entry_key` of the box folder `collection_dir`: everything below
/// `files/<entry_key>/` and `.hidden/<entry_key>/`, sorted by `rel` (see [`walk_files`] for what is
/// a file).
pub(super) fn entry_files(root: &Path, collection_dir: &str, entry_key: &str) -> Vec<EntryFile> {
    let dir = collection_dir.trim_matches('/');
    let mut out = Vec::new();
    for (top, hidden) in [(FILES_DIR, false), (HIDDEN_DIR, true)] {
        for f in walk_files(root.join(dir).join(format!("{top}/{entry_key}"))) {
            let Ok(below) = f.path.strip_prefix(root.join(dir)) else {
                continue;
            };
            out.push(EntryFile {
                rel: below.to_string_lossy().replace('\\', "/"),
                bytes: f.bytes,
                hidden,
                ignored: false,
            });
        }
    }
    let repo_paths: Vec<String> = out
        .iter()
        .filter(|f| !f.hidden)
        .map(|f| repo_path(dir, f))
        .collect();
    let ignored = git_ignored(root, &repo_paths);
    for f in out.iter_mut().filter(|f| !f.hidden) {
        f.ignored = ignored.contains(&repo_path(dir, f));
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    out
}

/// A size as `N B` under 1024 bytes, else one decimal of KB, MB or GB (1024 steps, rounded to the
/// nearest tenth; a size that rounds to 1024 of a unit reads in the next one).
pub(super) fn size_text(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut unit_bytes = 1024;
    for unit in ["KB", "MB", "GB"] {
        let tenths = (bytes * 10 + unit_bytes / 2) / unit_bytes;
        if tenths < 10 * 1024 || unit == "GB" {
            return format!("{}.{} {unit}", tenths / 10, tenths % 10);
        }
        unit_bytes *= 1024;
    }
    unreachable!("the GB step returns")
}

/// The repo-relative path of `f`, a file of the box folder `dir`: every answer names a file so.
fn repo_path(dir: &str, f: &EntryFile) -> String {
    match dir.trim_matches('/') {
        "" => f.rel.clone(),
        dir => format!("{dir}/{}", f.rel),
    }
}

/// The lines `show` the files of one entry of the box folder `dir` are printed with: `files:`, one
/// line per file (repo-relative) up to [`FILES_SHOWN`], then `  … N more: --json lists all`.
/// Empty when there is no file.
pub(super) fn file_lines(dir: &str, files: &[EntryFile]) -> String {
    if files.is_empty() {
        return String::new();
    }
    let mut text = String::from("files:\n");
    for f in files.iter().take(FILES_SHOWN) {
        let state = f.state();
        text.push_str(&format!(
            "  - {} ({}, {state})\n",
            repo_path(dir, f),
            size_text(f.bytes)
        ));
    }
    if files.len() > FILES_SHOWN {
        text.push_str(&format!(
            "  … {} more: --json lists all\n",
            files.len() - FILES_SHOWN
        ));
    }
    text
}

/// The JSON of the files of one entry of the box folder `dir`, each path repo-relative; the caller
/// leaves the key out when there is none.
pub(super) fn file_values(dir: &str, files: &[EntryFile]) -> Value {
    Value::Array(
        files
            .iter()
            .map(|f| {
                json!({
                    "path": repo_path(dir, f),
                    "bytes": f.bytes,
                    "state": f.state(),
                })
            })
            .collect(),
    )
}

/// Whether a link begins after `c`, as `check` reads one ([`unresolved_links`]): after whitespace or
/// a delimiter, and after the `*` of markdown bold when `c` itself stands where a link begins
/// (`begins`): `**files/k/a**` is a link, `x**files/k/a` is not.
fn link_begins_after(c: char, begins: bool) -> bool {
    c.is_whitespace() || is_delimiter(c) || (c == '*' && begins)
}

/// The body `body` of an entry of the box folder `from_dir` with each link to a file of the entry
/// `old_key` turned to the entry `new_key` of the box folder `to_dir`: the prefixes `files/<old_key>/`
/// and `.hidden/<old_key>/` (to `files/<new_key>/`, `.hidden/<new_key>/`) and the same with the box
/// folder written out, `<from_dir>/files/<old_key>/` (to `<to_dir>/files/<new_key>/`), the forms
/// `check` reads as a link ([`unresolved_links`]), where a link begins as `check` reads one (at the
/// start of the text, or after whitespace, `( ) [ ] < >`, a quote or a backtick, or the `*` of
/// markdown bold, [`link_begins_after`]). The same text
/// inside a longer path or a URL (`docs/files/<old_key>/`, `https://x/files/<old_key>/`) and the
/// folder of another key (`files/<old_key>-2/`) stay as they are.
pub(super) fn rewrite_file_links(
    body: &str,
    from_dir: &str,
    old_key: &str,
    to_dir: &str,
    new_key: &str,
) -> String {
    let (from_dir, to_dir) = (from_dir.trim_matches('/'), to_dir.trim_matches('/'));
    let prefixes: Vec<(String, String)> = [FILES_DIR, HIDDEN_DIR]
        .into_iter()
        .flat_map(|top| {
            [
                (format!("{top}/{old_key}/"), format!("{top}/{new_key}/")),
                (
                    format!("{from_dir}/{top}/{old_key}/"),
                    format!("{to_dir}/{top}/{new_key}/"),
                ),
            ]
        })
        .collect();
    let mut out = String::with_capacity(body.len());
    let (mut rest, mut begins) = (body, true);
    'text: while let Some(c) = rest.chars().next() {
        if begins {
            for (old, new) in &prefixes {
                if let Some(after) = rest.strip_prefix(old.as_str()) {
                    out.push_str(new);
                    (rest, begins) = (after, false);
                    continue 'text;
                }
            }
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
        begins = link_begins_after(c, begins);
    }
    out
}

/// Move the files of the entry `old_key` of the box folder `from_dir` to the entry `new_key` of the
/// box folder `to_dir` (both relative to `root`): `files/<old_key>/` to `files/<new_key>/` and
/// `.hidden/<old_key>/` to `.hidden/<new_key>/`, so each file keeps its state. A folder that is
/// absent is skipped, so a second call moves nothing. A destination file of other bytes, or one
/// that is no regular file, refuses the call before anything moves, and the refusal names every such
/// file; one of the same bytes is kept
/// and the source copy goes. A folder whose destination is absent moves whole, with what
/// [`entry_files`] does not list (a link to a folder); into an existing one each file moves. Returns
/// `(old, new)`, repo-relative, for each file, sorted as [`entry_files`] sorts them.
pub(super) fn move_entry_files(
    root: &Path,
    from_dir: &str,
    old_key: &str,
    to_dir: &str,
    new_key: &str,
) -> std::io::Result<Vec<(String, String)>> {
    let (from, to) = (from_dir.trim_matches('/'), to_dir.trim_matches('/'));
    let join = |dir: &str, rel: &str| {
        if dir.is_empty() {
            rel.to_string()
        } else {
            format!("{dir}/{rel}")
        }
    };
    let files = entry_files(root, from, old_key);
    let mut pairs: Vec<(String, String, bool)> = Vec::new();
    let mut conflicts: Vec<String> = Vec::new();
    for f in &files {
        let top = if f.hidden { HIDDEN_DIR } else { FILES_DIR };
        let below = &f.rel[top.len() + old_key.len() + 2..];
        let new_rel = format!("{top}/{new_key}/{below}");
        let (old, new) = (join(from, &f.rel), join(to, &new_rel));
        let same = match std::fs::symlink_metadata(root.join(&new)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => {
                conflicts.push(format!("cannot read {new}: {e}"));
                continue;
            }
            Ok(m) if m.is_file() && same_bytes(&root.join(&old), &root.join(&new))? => true,
            Ok(_) => {
                conflicts.push(format!("{new} exists and holds other bytes than {old}"));
                continue;
            }
        };
        pairs.push((old, new, same));
    }
    // Every conflict is named: the caller's hint is to clear the cause and run the move by
    // hand, and a cause left unnamed would be overwritten by it.
    if !conflicts.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            conflicts.join("; "),
        ));
    }
    let mut done: Vec<&str> = Vec::new();
    let failed = |e: std::io::Error, what: &str, done: &[&str]| {
        let before = if done.is_empty() {
            String::new()
        } else {
            format!(" (moved before it: {})", done.join(", "))
        };
        std::io::Error::new(e.kind(), format!("cannot move {what}: {e}{before}"))
    };
    for (top, hidden) in [(FILES_DIR, false), (HIDDEN_DIR, true)] {
        if !files.iter().any(|f| f.hidden == hidden) {
            continue;
        }
        let src = root.join(join(from, &format!("{top}/{old_key}")));
        let dest = root.join(join(to, &format!("{top}/{new_key}")));
        let ours = pairs
            .iter()
            .filter(|(old, _, _)| old.starts_with(&join(from, &format!("{top}/{old_key}/"))));
        if std::fs::symlink_metadata(&dest).is_err() {
            dest.parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::rename(&src, &dest))
                .map_err(|e| failed(e, &join(from, &format!("{top}/{old_key}/")), &done))?;
            done.extend(ours.map(|(old, _, _)| old.as_str()));
        } else {
            for (old, new, same) in ours {
                let moved = if *same {
                    std::fs::remove_file(root.join(old))
                } else {
                    root.join(new)
                        .parent()
                        .map_or(Ok(()), std::fs::create_dir_all)
                        .and_then(|()| std::fs::rename(root.join(old), root.join(new)))
                };
                moved.map_err(|e| failed(e, old, &done))?;
                done.push(old);
            }
            remove_empty_dirs(&src);
        }
        // An emptied `files/` or `.hidden/` goes; one that holds another entry's folder stays.
        let _ = std::fs::remove_dir(src.parent().unwrap_or(&src));
    }
    Ok(pairs.into_iter().map(|(old, new, _)| (old, new)).collect())
}

/// Remove `dir` and the folders below it that hold no file, deepest first.
fn remove_empty_dirs(dir: &Path) {
    if let Ok(read) = std::fs::read_dir(dir) {
        for e in read.flatten() {
            if e.file_type().is_ok_and(|k| k.is_dir()) {
                remove_empty_dirs(&e.path());
            }
        }
    }
    let _ = std::fs::remove_dir(dir);
}

/// The files a text `show` lists per entry before it counts the rest.
const FILES_SHOWN: usize = 20;

/// What `add --attach` did beside the entry it filed.
pub(super) struct AttachStep {
    pub attached: Vec<Attached>,
    /// `.gitignore` gained the line `.hidden/` ([`prepare_hidden`], after entry checks passed).
    pub gitignore: bool,
    /// With `gitignore`: `.gitignore` holds other changes no commit has ([`GITIGNORE_DIRTY`]).
    pub gitignore_dirty: bool,
    /// Why no file is attached: the copy was refused after the entry was filed.
    pub failed: Option<Refusal>,
    /// A copy that failed came after other files were copied: something is written.
    pub wrote: bool,
}

impl AttachStep {
    /// An attach step that stopped because [`prepare_hidden_after_write`] failed after the entry
    /// write: propagates whether `.gitignore` was modified so its note and commit line still fire.
    pub(super) fn failed_hidden(root: &Path, err: HiddenError) -> Self {
        AttachStep {
            attached: Vec::new(),
            gitignore: err.gitignore_changed,
            gitignore_dirty: gitignore_dirty(root, err.gitignore_changed),
            failed: Some(err.refusal),
            wrote: false,
        }
    }
}

/// Attach `sources` to the entry `entry_key` of the box folder `collection_dir`: [`plan_attach`],
/// then [`copy_planned`].
/// `gitignore` says whether [`prepare_hidden`] added the `.gitignore` line for this call. A hidden
/// copy runs only while git ignores the folder. `hashed` names the hidden files of the contract of the
/// entry's kind ([`super::contract::hashed_names`]): a hidden file it names gets its line in the hash
/// file, any other hidden file none, so an entry outside a contract gets no hash file.
pub(super) fn attach_step(
    root: &Path,
    collection_dir: &str,
    entry_key: &str,
    sources: &[PathBuf],
    hidden: bool,
    hashed: &[String],
    gitignore: bool,
) -> AttachStep {
    let copied = if hidden && !hidden_is_ignored(root, collection_dir) {
        Err((
            Refusal::new(format!(
                "git does not ignore {}/{HIDDEN_LINE}, so no hidden file is copied",
                collection_dir.trim_matches('/')
            )),
            false,
        ))
    } else {
        plan_attach(root, collection_dir, entry_key, sources, hidden, hashed)
            .map_err(|r| (r, false))
            .and_then(|plan| copy_planned(root, plan))
            .and_then(|mut attached| {
                // After the copies: the line of each hashed file, unchanged ones included.
                match write_hash_lines(root, collection_dir, entry_key, &attached, hashed) {
                    Ok(hash) => {
                        attached.extend(hash);
                        Ok(attached)
                    }
                    Err(r) => Err((r, true)),
                }
            })
    };
    let (attached, failed, wrote) = match copied {
        Ok(attached) => (attached, None, false),
        Err((r, wrote)) => (Vec::new(), Some(r), wrote),
    };
    AttachStep {
        attached,
        gitignore,
        gitignore_dirty: gitignore_dirty(root, gitignore),
        failed,
        wrote,
    }
}

impl AttachStep {
    /// Tell `guard` the files this call wrote.
    pub(super) fn tell(&self, guard: &BranchGuard<'_>) {
        guard.wrote(&self.committed());
        for file in self.attached.iter().filter(|a| a.hidden && !a.unchanged) {
            guard.hides(&file.rel);
        }
        if self.gitignore {
            guard.carries(".gitignore");
        }
    }

    /// The files this call wrote below `files/`: a commit or a git line takes them.
    pub(super) fn committed(&self) -> Vec<String> {
        self.attached
            .iter()
            .filter(|a| !a.hidden && !a.unchanged)
            .map(|a| a.rel.clone())
            .collect()
    }

    /// The lines of the answer of `add` to the box `key`, and the keys of its `--json` object: each
    /// file ([`attach_lines`]); when `line_for_files` (a batched box, whose flush records entries
    /// only) the git line of the committed files; then the `.gitignore` note and its git line. Where
    /// `guard` refuses a commit there is no git line: the refusal of the entry names these files too.
    pub(super) fn answer(
        &self,
        key: &str,
        entry_key: &str,
        line_for_files: bool,
        guard: &BranchGuard<'_>,
    ) -> (Vec<String>, Map<String, Value>) {
        let refused = guard.refuses();
        let mut lines = attach_lines(&self.attached);
        let mut fields = Map::new();
        fields.insert(
            "attached".into(),
            json!(self
                .attached
                .iter()
                .map(|a| {
                    let state = if a.hidden { "hidden" } else { "committed" };
                    json!({"path": a.rel, "state": state, "unchanged": a.unchanged})
                })
                .collect::<Vec<_>>()),
        );
        let committed = self.committed();
        if line_for_files && !committed.is_empty() {
            let rels: Vec<&str> = committed.iter().map(String::as_str).collect();
            let line = (!refused).then(|| commit_line(key, "attach", entry_key, &rels));
            let printed = line.as_ref().and_then(|line| line.as_ref().ok());
            fields.insert("files_commit".into(), json!(printed));
            lines.extend(line.map(|line| line.unwrap_or_else(|why| why)));
        }
        if self.gitignore {
            let note = hidden_added(self.gitignore_dirty);
            lines.push(note.clone());
            let line = (!refused).then(|| commit_line(key, "ignore", ".hidden/", &[".gitignore"]));
            let printed = line.as_ref().and_then(|line| line.as_ref().ok());
            fields.insert(
                "gitignore".into(),
                json!({"path": ".gitignore", "note": note, "commit": printed}),
            );
            lines.extend(line.map(|line| line.unwrap_or_else(|why| why)));
        }
        (lines, fields)
    }
}

/// A committed file above this many bytes is noted by `check`.
const BIG_FILE_BYTES: u64 = 5 * 1024 * 1024;

/// What `check` says of the files of a box: findings (the exit code is 1) and notes (it is not).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct FileReport {
    pub findings: Vec<String>,
    pub notes: Vec<String>,
}

/// More words joined onto a link that is not on disk, for a name with spaces.
const JOINED_WORDS: usize = 5;

fn is_delimiter(c: char) -> bool {
    matches!(c, '(' | ')' | '[' | ']' | '<' | '>' | '"' | '\'' | '`')
}

/// `token` without trailing `. , ; : ? ! *` and without a `:<digits>` line suffix.
fn strip_tail(token: &str) -> &str {
    const TAIL: [char; 7] = ['.', ',', ';', ':', '?', '!', '*'];
    let t = token.trim_end_matches(TAIL);
    let digits = t.len() - t.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    match t[..t.len() - digits].strip_suffix(':') {
        Some(head) if digits > 0 => head.trim_end_matches(TAIL),
        _ => t,
    }
}

fn percent_decoded(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = b
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok());
        match (b[i], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The destinations of the markdown links `[text](dest)` and `[text](<dest>)` of `text`, percent
/// decoded, and `text` with each destination blanked. The angle form may hold spaces.
fn markdown_dests(text: &str) -> (Vec<String>, String) {
    let (mut dests, mut rest_text, mut rest) = (Vec::new(), String::new(), text);
    while let Some(i) = rest.find("](") {
        rest_text.push_str(&rest[..i + 2]);
        let after = &rest[i + 2..];
        let (dest, used) = match after.strip_prefix('<') {
            Some(a) => a.find('>').map_or(("", 0), |j| (&a[..j], j + 2)),
            None => {
                let j = after
                    .find(|c: char| c.is_whitespace() || c == ')')
                    .unwrap_or(after.len());
                (&after[..j], j)
            }
        };
        dests.push(percent_decoded(dest));
        rest_text.push_str(&" ".repeat(used));
        rest = &after[used..];
    }
    rest_text.push_str(rest);
    (dests, rest_text)
}

/// The links of an entry body that name no file on disk, as `files/<key>/…` or `.hidden/<key>/…`
/// (relative to the box folder `base`, whose repo-relative path is `dir`), each once.
///
/// A link is the destination of a markdown link (taken whole, `<…>` may hold spaces, `%20`
/// decoded), or a run of text that ends at whitespace, `( ) [ ] < >`, a quote or a backtick.
/// Trailing `. , ; : ? ! *` and a `:<digits>` suffix are stripped, and leading `*` of markdown
/// bold too. It begins with `files/` or `.hidden/` (or `<dir>/files/`, `<dir>/.hidden/`), its
/// second segment is the key of an entry of this box (`keys`), a third names a path below it, and
/// no segment is empty or `..`; a token with `* { }` or `…` is a pattern and not a link. When the
/// token is not on disk, up to [`JOINED_WORDS`] following words are joined onto it (a name with
/// spaces, as `show` prints it) and the link stands if any such name exists. Anything else
/// (`profiles/…`, `other/files/…`, `files/<key>` alone, a key of no entry) is not a link.
fn unresolved_links(text: &str, dir: &str, keys: &HashSet<String>, base: &Path) -> Vec<String> {
    let prefix = format!("{}/", dir.trim_matches('/'));
    let rel_of = |t: &str| {
        let t = strip_tail(t).trim_start_matches('*');
        t.strip_prefix(&prefix)
            .map_or_else(|| t.to_string(), str::to_string)
    };
    let is_link = |rel: &str| {
        let segs: Vec<&str> = rel.split('/').collect();
        segs.len() >= 3
            && [FILES_DIR, HIDDEN_DIR].contains(&segs[0])
            && keys.contains(segs[1])
            && segs.iter().all(|s| !s.is_empty() && *s != "..")
            && !rel.contains(['*', '{', '}', '…'])
    };
    let (dests, rest) = markdown_dests(text);
    let words: Vec<&str> = rest.split_whitespace().collect();
    let mut found: Vec<(String, Vec<String>)> = dests.iter().map(|d| (rel_of(d), vec![])).collect();
    for (i, word) in words.iter().enumerate() {
        let pieces: Vec<&str> = word.split(is_delimiter).collect();
        for (n, piece) in pieces.iter().enumerate() {
            let mut joined = Vec::new();
            if n + 1 == pieces.len() {
                let mut name = piece.to_string();
                for follower in words.iter().skip(i + 1).take(JOINED_WORDS) {
                    let head = follower.split(is_delimiter).next().unwrap_or("");
                    name = format!("{name} {head}");
                    joined.push(rel_of(&name));
                    if head.len() < follower.len() {
                        break;
                    }
                }
            }
            found.push((rel_of(piece), joined));
        }
    }
    let mut out: Vec<String> = Vec::new();
    for (rel, joined) in found {
        let on_disk = |r: &str| base.join(r).exists();
        if is_link(&rel)
            && !on_disk(&rel)
            && !joined.iter().any(|j| on_disk(j))
            && !out.contains(&rel)
        {
            out.push(rel);
        }
    }
    out
}

/// The files of the box `loaded`, judged for `check`:
/// - a folder `files/<name>/` that no entry of the box (archived ones included) is keyed `<name>`;
/// - for each live entry (status class not terminal), each link to `files/…` that is not on disk
///   (a finding) and each link to `.hidden/…` that is not on disk (a note: another machine's file);
/// - a `.hidden/` folder that git does not ignore (a finding; no `.hidden/` folder, no git call);
/// - a file below `files/` above 5 MB (a note).
///
/// A file directly in `.hidden/` and a folder `.hidden/<name>/` with no entry are not reported.
pub(super) fn file_report(root: &Path, loaded: &LoadedCollection) -> FileReport {
    let dir = loaded.dir.trim_matches('/');
    let base = root.join(dir);
    let mut report = FileReport::default();
    let node = loaded.node();
    let keys: HashSet<String> = node.entries.iter().map(|e| e.key.to_string()).collect();

    if let Ok(read) = std::fs::read_dir(base.join(FILES_DIR)) {
        let mut orphans: Vec<String> = read
            .flatten()
            .filter(|e| std::fs::metadata(e.path()).is_ok_and(|m| m.is_dir()))
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|name| !keys.contains(name))
            .collect();
        orphans.sort();
        report.findings.extend(orphans.into_iter().map(|name| {
            format!(
                "{dir}/{FILES_DIR}/{name}/: no entry of this box has the key {name}; move it to \
                 the entry's key, or delete the folder"
            )
        }));

        // A link is never a big committed file: git commits a link as a small blob.
        let mut big: Vec<(String, u64)> = walk_files(base.join(FILES_DIR))
            .into_iter()
            .filter(|f| !f.link && f.bytes > BIG_FILE_BYTES)
            .filter_map(|f| {
                let below = f.path.strip_prefix(&base).ok()?;
                Some((below.to_string_lossy().replace('\\', "/"), f.bytes))
            })
            .collect();
        big.sort();
        report.notes.extend(big.into_iter().map(|(rel, bytes)| {
            format!(
                "{dir}/{rel}: {}, committed; attach it with --hidden to keep it out of git",
                size_text(bytes)
            )
        }));
    }

    let schema = loaded.schema();
    for entry in node.entries.iter().filter(|e| !e.archived) {
        if class_of(schema, &entry.meta) == Some(StatusClass::Terminal) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(root.join(&entry.rel_path)) else {
            continue;
        };
        for link in unresolved_links(&text, dir, &keys, &base) {
            if link.starts_with(HIDDEN_DIR) {
                report.notes.push(format!(
                    "{}: links {link}, which is not on this machine",
                    entry.rel_path
                ));
            } else {
                report.findings.push(format!(
                    "{}: links {link}, which does not exist; attach the file again or edit the link",
                    entry.rel_path
                ));
            }
        }
    }

    // The file contract of the readme: a live entry of a kind with a contract, in a status it binds.
    // A `promoted` entry is not judged: `promote` moved its files to the target, which holds them to
    // its own contract. The gate asked the source's contract before the move.
    let (mut absent_files, mut absent_entries) = (0usize, 0usize);
    for entry in node.entries.iter().filter(|e| !e.archived) {
        if entry.meta.status == super::promote::PROMOTED {
            continue;
        }
        let Some(contract) = schema.files.get(entry.meta.entry_kind.as_str()) else {
            continue;
        };
        if !binds(contract, &entry.meta.status) {
            continue;
        }
        let verdict = evaluate(
            root,
            &loaded.address.to_string(),
            dir,
            Some(&entry.key.to_string()),
            contract,
            &[],
        );
        report.findings.extend(verdict.problems);
        if !verdict.absent_hidden.is_empty() {
            absent_files += verdict.absent_hidden.len();
            absent_entries += 1;
        }
    }
    if absent_files > 0 {
        let (f, fs, hashes) = if absent_files == 1 {
            ("file", "is", "its hash was")
        } else {
            ("files", "are", "their hashes were")
        };
        let e = if absent_entries == 1 {
            "entry"
        } else {
            "entries"
        };
        report.notes.push(format!(
            "{absent_files} hidden {f} of {absent_entries} {e} {fs} not on this clone; {hashes} not verified"
        ));
    }

    if base.join(HIDDEN_DIR).is_dir() && !hidden_is_ignored(root, dir) {
        let has_line = std::fs::read_to_string(root.join(".gitignore"))
            .is_ok_and(|t| t.lines().any(|l| l.trim() == HIDDEN_LINE));
        let remedy = match negation_of(root, dir) {
            None if !has_line => format!("; add the line {HIDDEN_LINE} to .gitignore"),
            _ => format!(": {}; remove that override", override_of(root, dir)),
        };
        report.findings.push(format!(
            "{HIDDEN_DIR}/ of this box is not ignored by git, so its files are visible to git status{remedy}"
        ));
    }
    report
}

#[cfg(test)]
mod tests {
    use super::super::guard::tests::no_guard;
    use super::*;

    const DIR: &str = "docs/boxes/bugs/bugs";

    /// A real repository: `git check-ignore` needs one.
    fn repo() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let out = std::process::Command::new("git")
            .args(["init", "-q", "-b", "main"])
            .current_dir(d.path())
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .output()
            .unwrap();
        assert!(out.status.success());
        // A global excludes file of the developer must not decide these tests: the repository's own
        // configuration points at an empty one.
        let empty = d.path().join(".git").join("empty-excludes");
        std::fs::write(&empty, "").unwrap();
        let out = std::process::Command::new("git")
            .args(["config", "core.excludesFile"])
            .arg(&empty)
            .current_dir(d.path())
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .output()
            .unwrap();
        assert!(out.status.success());
        // Likewise a global attributes file (`text=auto`, `eol`) must not change the committed bytes.
        let empty_attrs = d.path().join(".git").join("empty-attributes");
        std::fs::write(&empty_attrs, "").unwrap();
        let out = std::process::Command::new("git")
            .args(["config", "core.attributesFile"])
            .arg(&empty_attrs)
            .current_dir(d.path())
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .output()
            .unwrap();
        assert!(out.status.success());
        d
    }

    #[test]
    fn a_git_ignored_file_below_files_is_labelled_ignored_not_committed() {
        let d = repo();
        let root = d.path();
        std::fs::write(root.join(".gitignore"), "__pycache__/\n").unwrap();
        let folder = root.join(DIR).join("files/k");
        std::fs::create_dir_all(folder.join("__pycache__")).unwrap();
        std::fs::write(folder.join("a.py"), "x").unwrap();
        std::fs::write(folder.join("__pycache__/a.pyc"), "x").unwrap();

        let files = entry_files(root, DIR, "k");
        let text = file_lines(DIR, &files);
        assert!(text.contains("a.py (1 B, committed)"), "{text}");
        assert!(text.contains("a.pyc (1 B, ignored)"), "{text}");
        let json = file_values(DIR, &files).to_string();
        assert!(json.contains("\"state\":\"ignored\""), "{json}");
    }

    fn ignore_of(d: &tempfile::TempDir) -> String {
        std::fs::read_to_string(d.path().join(".gitignore")).unwrap()
    }

    #[test]
    fn size_text_is_bytes_under_1024_else_one_decimal_rounded() {
        for (bytes, text) in [
            (0, "0 B"),
            (1023, "1023 B"),
            (1024, "1.0 KB"),
            (1536, "1.5 KB"),
            // The nearest tenth, not the cut one (1.4999 KB reads 1.5 KB).
            (1535, "1.5 KB"),
            // A size that rounds to 1024 of a unit reads in the next unit.
            (1048575, "1.0 MB"),
            (1048576, "1.0 MB"),
            (1468007, "1.4 MB"),
            // A file just over the 5 MiB the `check` note names still reads 5.0 MB: one decimal
            // cannot tell it from 5 MiB.
            (5 * 1048576 + 1, "5.0 MB"),
            (5 * 1048576 + 60000, "5.1 MB"),
            (1073741824, "1.0 GB"),
            (5 * 1073741824, "5.0 GB"),
        ] {
            assert_eq!(size_text(bytes), text, "{bytes}");
        }
    }

    #[test]
    fn ensure_appends_the_line_once() {
        let d = repo();
        assert!(ensure_hidden_ignored(d.path(), DIR).unwrap());
        assert_eq!(ignore_of(&d), ".hidden/\n");
        assert!(!ensure_hidden_ignored(d.path(), DIR).unwrap());
        assert_eq!(ignore_of(&d), ".hidden/\n");
    }

    #[test]
    fn ensure_puts_the_line_on_its_own_line() {
        let d = repo();
        std::fs::write(d.path().join(".gitignore"), "target").unwrap();
        assert!(ensure_hidden_ignored(d.path(), DIR).unwrap());
        assert_eq!(ignore_of(&d), "target\n.hidden/\n");
    }

    #[test]
    fn ensure_asks_git_not_the_file() {
        let d = repo();
        std::fs::write(d.path().join(".gitignore"), "*.pdf\n").unwrap();
        assert!(!hidden_is_ignored(d.path(), DIR));
        assert!(ensure_hidden_ignored(d.path(), DIR).unwrap());
        assert_eq!(ignore_of(&d), "*.pdf\n.hidden/\n");

        let other = repo();
        std::fs::write(other.path().join(".gitignore"), "**/.hidden\n").unwrap();
        assert!(hidden_is_ignored(other.path(), DIR));
        assert!(!ensure_hidden_ignored(other.path(), DIR).unwrap());
        assert_eq!(ignore_of(&other), "**/.hidden\n");
    }

    #[test]
    fn a_negated_hidden_folder_gets_the_line_after_it() {
        let d = repo();
        std::fs::write(d.path().join(".gitignore"), "!.hidden/\n").unwrap();
        assert!(!hidden_is_ignored(d.path(), DIR));
        assert!(ensure_hidden_ignored(d.path(), DIR).unwrap());
        assert_eq!(ignore_of(&d), "!.hidden/\n.hidden/\n");
        assert!(hidden_is_ignored(d.path(), DIR));
    }

    /// Commit the `.gitignore` of the repository `d` holding `text`.
    fn commit_gitignore(d: &tempfile::TempDir, text: &str) {
        std::fs::write(d.path().join(".gitignore"), text).unwrap();
        for args in [
            &["add", "--", ".gitignore"][..],
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
                "commit",
                "-q",
                "-m",
                "ignore",
            ][..],
        ] {
            let out = std::process::Command::new("git")
                .args(args)
                .current_dir(d.path())
                .env_remove("GIT_DIR")
                .env_remove("GIT_INDEX_FILE")
                .env_remove("GIT_WORK_TREE")
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
        }
    }

    /// The printed commit line of `.gitignore` takes the whole file by pathspec, so a change of it
    /// that no commit has (a peer's edit in a shared checkout) rides along: the note of the append
    /// says so in one line. A file whose only change is the appended line, committed or new, gets no
    /// warning.
    #[test]
    fn the_note_of_the_append_warns_of_other_uncommitted_gitignore_changes() {
        let d = repo();
        commit_gitignore(&d, "target/\n");
        std::fs::write(d.path().join(".gitignore"), "target/\npeer/\n").unwrap();
        let (added, note) = ignore_hidden(d.path(), DIR);
        assert!(added);
        let note = note.unwrap();
        assert!(note.starts_with(HIDDEN_ADDED), "{note}");
        assert!(note.contains(GITIGNORE_DIRTY), "{note}");
        assert!(!note.contains('\n'), "one line: {note}");

        let clean = repo();
        commit_gitignore(&clean, "target");
        let (added, note) = ignore_hidden(clean.path(), DIR);
        assert!(added);
        assert_eq!(note.as_deref(), Some(HIDDEN_ADDED));

        let fresh = repo();
        let (added, note) = ignore_hidden(fresh.path(), DIR);
        assert!(added);
        assert_eq!(note.as_deref(), Some(HIDDEN_ADDED));
    }

    /// Under `core.autocrlf=true` or a `.gitattributes` eol rule a clean checkout holds CRLF where
    /// the blob holds LF: git sees no change, so the note warns of none. A real extra line still
    /// warns.
    #[test]
    fn the_note_of_the_append_compares_in_gits_eol_normalization() {
        let eol = |d: &tempfile::TempDir, name: &str| {
            if name == ".gitattributes" {
                std::fs::write(d.path().join(".gitattributes"), "* text eol=crlf\n").unwrap();
                return;
            }
            let out = std::process::Command::new("git")
                .args(["config", "core.autocrlf", "true"])
                .current_dir(d.path())
                .env_remove("GIT_DIR")
                .env_remove("GIT_INDEX_FILE")
                .env_remove("GIT_WORK_TREE")
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
        };
        for name in ["core.autocrlf", ".gitattributes"] {
            let clean = repo();
            eol(&clean, name);
            commit_gitignore(&clean, "target/\n");
            // What a checkout writes: CRLF in the working tree, LF in the blob.
            std::fs::write(clean.path().join(".gitignore"), "target/\r\n").unwrap();
            let (added, note) = ignore_hidden(clean.path(), DIR);
            assert!(added, "{name}");
            assert_eq!(note.as_deref(), Some(HIDDEN_ADDED), "{name}");

            let dirty = repo();
            eol(&dirty, name);
            commit_gitignore(&dirty, "target/\n");
            std::fs::write(dirty.path().join(".gitignore"), "target/\r\npeer/\r\n").unwrap();
            let (added, note) = ignore_hidden(dirty.path(), DIR);
            assert!(added, "{name}");
            assert!(note.unwrap().contains(GITIGNORE_DIRTY), "{name}");
        }
    }

    /// A committed `.gitignore` that holds CRLF is not converted by an auto eol mode (git keeps the
    /// index's CRLF), so an eol-only rewrite of it by a peer is a change `git add` takes: the note
    /// warns of it, and not of the untouched CRLF file.
    #[test]
    fn the_note_of_the_append_warns_of_an_eol_only_edit_of_a_crlf_blob() {
        let config = |d: &tempfile::TempDir, value: &str| {
            let out = std::process::Command::new("git")
                .args(["config", "core.autocrlf", value])
                .current_dir(d.path())
                .env_remove("GIT_DIR")
                .env_remove("GIT_INDEX_FILE")
                .env_remove("GIT_WORK_TREE")
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
        };
        let crlf_repo = || {
            let d = repo();
            // No conversion on the way in (a developer's global setting must not decide): the blob
            // holds CRLF.
            config(&d, "false");
            commit_gitignore(&d, "target/\r\n");
            config(&d, "true");
            d
        };
        let clean = crlf_repo();
        let (added, note) = ignore_hidden(clean.path(), DIR);
        assert!(added);
        assert_eq!(note.as_deref(), Some(HIDDEN_ADDED));

        let eol_only = crlf_repo();
        std::fs::write(eol_only.path().join(".gitignore"), "target/\n").unwrap();
        let (added, note) = ignore_hidden(eol_only.path(), DIR);
        assert!(added);
        assert!(note.unwrap().contains(GITIGNORE_DIRTY));
    }

    /// When git itself fails the check cannot tell, so it warns: a repository whose config git
    /// cannot read gives the warning even for a file that holds the appended line alone.
    #[test]
    fn the_check_warns_when_git_fails() {
        let d = repo();
        std::fs::write(d.path().join(".gitignore"), format!("{HIDDEN_LINE}\n")).unwrap();
        assert!(!gitignore_has_other_changes(d.path()));
        std::fs::write(d.path().join(".git/config"), "[core\n").unwrap();
        assert!(gitignore_has_other_changes(d.path()));
    }

    /// The refusal of a hidden attach that follows the append prints the `.gitignore` commit line,
    /// and warns the same way as the note of the append when the file holds other changes. The
    /// branch that added the line but finds a subfolder rule overriding it warns too, since its
    /// line goes into the commit of the box.
    #[test]
    fn every_gitignore_commit_line_of_the_files_module_warns_of_other_changes() {
        let refusal = || Refusal {
            reason: "no".to_string(),
            hint: None,
        };
        let dirty = repo();
        commit_gitignore(&dirty, "target/\n");
        std::fs::write(
            dirty.path().join(".gitignore"),
            "target/\npeer/\n.hidden/\n",
        )
        .unwrap();
        let hint = with_gitignore_note(
            refusal(),
            "k",
            true,
            gitignore_dirty(dirty.path(), true),
            &BranchGuard::new(dirty.path()),
        )
        .hint
        .unwrap();
        assert!(hint.contains("git add"), "{hint}");
        assert!(hint.contains(GITIGNORE_DIRTY), "{hint}");
        // The warning says to read the diff first: it comes before the line it warns about.
        assert!(
            hint.find(GITIGNORE_DIRTY).unwrap() < hint.find("git add").unwrap(),
            "{hint}"
        );

        let clean = repo();
        commit_gitignore(&clean, "target/\n");
        std::fs::write(clean.path().join(".gitignore"), "target/\n.hidden/\n").unwrap();
        let hint = with_gitignore_note(
            refusal(),
            "k",
            true,
            gitignore_dirty(clean.path(), true),
            &BranchGuard::new(clean.path()),
        )
        .hint
        .unwrap();
        assert!(!hint.contains(GITIGNORE_DIRTY), "{hint}");

        let overridden = repo();
        commit_gitignore(&overridden, "target/\n");
        std::fs::write(overridden.path().join(".gitignore"), "target/\npeer/\n").unwrap();
        std::fs::create_dir_all(overridden.path().join("docs")).unwrap();
        std::fs::write(overridden.path().join("docs/.gitignore"), "!.hidden/\n").unwrap();
        let (added, note) = ignore_hidden(overridden.path(), DIR);
        let note = note.unwrap();
        assert!(added);
        assert!(note.contains("still does not ignore"), "{note}");
        assert!(note.contains(GITIGNORE_DIRTY), "{note}");
    }

    /// A blob that holds CRLF is compared byte for byte, and a working file that cannot be read is
    /// a change: the printed commit line cannot be trusted to hold the line alone.
    // mutation: `map_or(false, ...)` in the CRLF branch of `gitignore_has_other_changes`.
    #[test]
    fn a_crlf_gitignore_that_cannot_be_read_counts_as_other_changes() {
        let d = repo();
        // No conversion on the way in (a developer's global setting must not decide): the blob
        // holds CRLF.
        let out = std::process::Command::new("git")
            .args(["config", "core.autocrlf", "false"])
            .current_dir(d.path())
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        commit_gitignore(&d, "target/\r\n");
        // The branch under test needs a blob that holds the CR: a global `text=auto` attributes
        // file would store LF, and the test would then pass through the other branch.
        let blob = std::process::Command::new("git")
            .args(["cat-file", "-p", "HEAD:.gitignore"])
            .current_dir(d.path())
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .output()
            .unwrap();
        assert!(blob.status.success(), "{blob:?}");
        assert_eq!(blob.stdout, b"target/\r\n", "the blob holds the CR");
        std::fs::remove_file(d.path().join(".gitignore")).unwrap();
        assert!(gitignore_has_other_changes(d.path()));
        // The control: the same blob with the line appended in its own bytes is clean.
        std::fs::write(d.path().join(".gitignore"), "target/\r\n.hidden/\n").unwrap();
        assert!(!gitignore_has_other_changes(d.path()));
    }

    /// A second make in the override case adds no line and says nothing: the file holds the line
    /// already, so the note is not repeated.
    #[test]
    fn a_second_ignore_hidden_in_the_override_case_is_silent() {
        let overridden = repo();
        commit_gitignore(&overridden, "target/\n");
        std::fs::create_dir_all(overridden.path().join("docs")).unwrap();
        std::fs::write(overridden.path().join("docs/.gitignore"), "!.hidden/\n").unwrap();
        let (added, note) = ignore_hidden(overridden.path(), DIR);
        assert!(added && note.is_some());
        assert_eq!(ignore_hidden(overridden.path(), DIR), (false, None));
    }

    /// Git never reads a `.gitignore` that is a link, so the line goes to the target and git still
    /// does not ignore the folder: the note names the link, not a `.gitignore` in a subfolder.
    #[cfg(unix)]
    #[test]
    fn a_symlinked_gitignore_is_named_as_the_cause_not_a_subfolder_one() {
        let d = repo();
        std::fs::write(d.path().join("real-ignore"), "target/\n").unwrap();
        std::os::unix::fs::symlink("real-ignore", d.path().join(".gitignore")).unwrap();
        let (added, note) = ignore_hidden(d.path(), DIR);
        let note = note.unwrap();
        assert!(added);
        assert!(note.contains("still does not ignore"), "{note}");
        assert!(note.contains("the .gitignore is a link"), "{note}");
        assert!(!note.contains("in a subfolder"), "{note}");
    }

    /// A `.gitignore` that `HEAD` lacks counts as empty, and one deleted from the working tree is
    /// recreated holding the line alone: both differ from `HEAD` by more than the line when they do.
    #[test]
    fn the_note_of_the_append_judges_an_untracked_or_deleted_gitignore_against_head() {
        let git_in = |d: &tempfile::TempDir, args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args([
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "core.hooksPath=/dev/null",
                ])
                .args(args)
                .current_dir(d.path())
                .env_remove("GIT_DIR")
                .env_remove("GIT_INDEX_FILE")
                .env_remove("GIT_WORK_TREE")
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
        };
        let with_head = || {
            let d = repo();
            std::fs::write(d.path().join("a"), "a\n").unwrap();
            git_in(&d, &["add", "a"]);
            git_in(&d, &["commit", "-q", "-m", "a"]);
            d
        };
        let untracked_alone = with_head();
        let (added, note) = ignore_hidden(untracked_alone.path(), DIR);
        assert!(added);
        assert_eq!(note.as_deref(), Some(HIDDEN_ADDED));

        let untracked_more = with_head();
        std::fs::write(untracked_more.path().join(".gitignore"), "peer/\n").unwrap();
        let (added, note) = ignore_hidden(untracked_more.path(), DIR);
        assert!(added);
        assert!(note.unwrap().contains(GITIGNORE_DIRTY));

        let deleted = repo();
        commit_gitignore(&deleted, "target/\n");
        std::fs::remove_file(deleted.path().join(".gitignore")).unwrap();
        let (added, note) = ignore_hidden(deleted.path(), DIR);
        assert!(added);
        assert!(note.unwrap().contains(GITIGNORE_DIRTY));
    }

    /// The attach answer that prints the `.gitignore` commit line says the same warning, in the
    /// text and in the `gitignore` object of `--json`.
    #[test]
    fn the_attach_answer_warns_of_other_uncommitted_gitignore_changes() {
        let d = repo();
        commit_gitignore(&d, "target/\n");
        std::fs::write(d.path().join(".gitignore"), "target/\npeer/\n").unwrap();
        let added = prepare_hidden(d.path(), DIR).unwrap();
        assert!(added);
        let step = attach_step(d.path(), DIR, "e", &[], true, &[], added);
        let (lines, fields) = step.answer("k", "e", false, &no_guard());
        let note = format!("{HIDDEN_ADDED}; {GITIGNORE_DIRTY}");
        assert!(lines.contains(&note), "{lines:?}");
        assert_eq!(fields["gitignore"]["note"], json!(note));
    }

    /// A folder with the files `(name, bytes)`, each given back by its absolute path.
    fn sources(files: &[(&str, &str)]) -> (tempfile::TempDir, Vec<String>) {
        let d = tempfile::tempdir().unwrap();
        let paths = files
            .iter()
            .map(|(name, bytes)| {
                let p = d.path().join(name);
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                std::fs::write(&p, bytes).unwrap();
                p.to_string_lossy().into_owned()
            })
            .collect();
        (d, paths)
    }

    /// Every file below `root`, root-relative and sorted.
    fn files_below(root: &Path) -> Vec<String> {
        let mut out = Vec::new();
        let mut dirs = vec![root.to_path_buf()];
        while let Some(dir) = dirs.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                } else {
                    out.push(p.strip_prefix(root).unwrap().to_string_lossy().into_owned());
                }
            }
        }
        out.sort();
        out
    }

    #[test]
    fn attach_copies_into_files_or_hidden_and_says_where() {
        let (_s, src) = sources(&[("a.pdf", "A")]);
        let root = tempfile::tempdir().unwrap();
        let paths = check_sources(root.path(), &src).unwrap();
        let got = attach(root.path(), DIR, "2026-11-24-e", &paths, false).unwrap();
        let rel = format!("{DIR}/files/2026-11-24-e/a.pdf");
        assert_eq!(
            got,
            [Attached {
                rel: rel.clone(),
                hidden: false,
                unchanged: false
            }]
        );
        assert_eq!(
            std::fs::read_to_string(root.path().join(&rel)).unwrap(),
            "A"
        );
        let hidden = attach(root.path(), DIR, "2026-11-24-e", &paths, true).unwrap();
        assert_eq!(hidden[0].rel, format!("{DIR}/.hidden/2026-11-24-e/a.pdf"));
        assert!(hidden[0].hidden);
        assert_eq!(
            attach_lines(&[got[0].clone(), hidden[0].clone()]),
            [
                format!("attached: {rel} (committed)"),
                format!("attached: {DIR}/.hidden/2026-11-24-e/a.pdf (hidden)"),
            ]
        );
    }

    #[test]
    fn attach_of_the_same_bytes_is_unchanged() {
        let (_s, src) = sources(&[("a.pdf", "A")]);
        let root = tempfile::tempdir().unwrap();
        git_in(root.path(), &["init", "-q", "."]);
        let paths = check_sources(root.path(), &src).unwrap();
        attach(root.path(), DIR, "e", &paths, false).unwrap();
        git_in(root.path(), &["add", "--", &format!("{DIR}/files/e/a.pdf")]);
        commit_in(root.path());
        let dest = root.path().join(format!("{DIR}/files/e/a.pdf"));
        // A read-only destination: a rewrite would fail, so a pass shows it was left alone.
        let mut perms = std::fs::metadata(&dest).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&dest, perms).unwrap();
        let again = attach(root.path(), DIR, "e", &paths, false).unwrap();
        assert!(again[0].unchanged, "{again:?}");
        assert_eq!(
            attach_lines(&again),
            [format!(
                "attached: {DIR}/files/e/a.pdf (committed) (unchanged)"
            )]
        );
    }

    /// Run `git args` in `dir`; it must succeed.
    fn git_in(dir: &Path, args: &[&str]) {
        assert!(super::super::batch::git(dir)
            .args(args)
            .status()
            .unwrap()
            .success());
    }

    // A glob character in the name is no pattern: a tracked `a1.pdf` does not track `a[1].pdf`.
    #[test]
    fn a_glob_character_in_a_file_name_does_not_make_it_tracked() {
        let (_s, src) = sources(&[("a[1].pdf", "A")]);
        let root = tempfile::tempdir().unwrap();
        git_in(root.path(), &["init", "-q", "."]);
        let paths = check_sources(root.path(), &src).unwrap();
        let first = attach(root.path(), DIR, "e", &paths, false).unwrap();
        let dir = root.path().join(format!("{DIR}/files/e"));
        std::fs::write(dir.join("a1.pdf"), "A").unwrap();
        git_in(
            root.path(),
            &["add", "--", &format!("{DIR}/files/e/a1.pdf")],
        );
        commit_in(root.path());
        let again = attach(root.path(), DIR, "e", &paths, false).unwrap();
        assert!(!again[0].unchanged, "{first:?} {again:?}");
    }

    // An untracked file of the same bytes is not written again: a read-only one (the source's
    // mode comes along with `fs::copy`) would refuse the copy.
    #[test]
    fn attach_of_an_untracked_read_only_file_of_the_same_bytes_writes_nothing() {
        let (_s, src) = sources(&[("a.pdf", "A")]);
        let mut perms = std::fs::metadata(&src[0]).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&src[0], perms).unwrap();
        let root = tempfile::tempdir().unwrap();
        git_in(root.path(), &["init", "-q", "."]);
        let paths = check_sources(root.path(), &src).unwrap();
        attach(root.path(), DIR, "e", &paths, false).unwrap();
        let again = attach(root.path(), DIR, "e", &paths, false).unwrap();
        assert!(!again[0].unchanged, "untracked: {again:?}");
        let step = attach_step(root.path(), DIR, "e", &paths, false, &[], false);
        assert!(step.failed.is_none(), "{:?}", step.failed);
        assert_eq!(step.committed(), [again[0].rel.clone()]);
    }

    /// Commit what is staged in `dir`, with an inline identity.
    fn commit_in(dir: &Path) {
        git_in(
            dir,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
                "commit",
                "-q",
                "-m",
                "c",
            ],
        );
    }

    // bug 2026-11-25-a-staged-only-attached-file-is-labelled-committed-and: `unchanged` says HEAD
    // holds the file; a file that is only staged is in the index and not committed.
    #[test]
    fn attach_of_a_staged_only_file_of_the_same_bytes_is_not_unchanged() {
        let (_s, src) = sources(&[("a.pdf", "A")]);
        let root = tempfile::tempdir().unwrap();
        git_in(root.path(), &["init", "-q", "."]);
        let paths = check_sources(root.path(), &src).unwrap();
        let first = attach(root.path(), DIR, "e", &paths, false).unwrap();
        git_in(root.path(), &["add", "--", &first[0].rel]);
        let staged = attach(root.path(), DIR, "e", &paths, false).unwrap();
        assert!(!staged[0].unchanged, "staged only: {staged:?}");
        commit_in(root.path());
        let committed = attach(root.path(), DIR, "e", &paths, false).unwrap();
        assert!(committed[0].unchanged, "committed: {committed:?}");
    }

    // A file HEAD holds but whose working copy was changed by hand (here to the bytes of the source)
    // is modified, not unchanged: its commit line must come back, staged or not.
    #[test]
    fn attach_of_a_modified_tracked_file_is_not_unchanged() {
        let (_s, src_a) = sources(&[("a.pdf", "A")]);
        let (_s2, src_b) = sources(&[("a.pdf", "B")]);
        let root = tempfile::tempdir().unwrap();
        git_in(root.path(), &["init", "-q", "."]);
        let pa = check_sources(root.path(), &src_a).unwrap();
        let pb = check_sources(root.path(), &src_b).unwrap();
        let first = attach(root.path(), DIR, "e", &pa, false).unwrap();
        git_in(root.path(), &["add", "--", &first[0].rel]);
        commit_in(root.path());
        std::fs::write(root.path().join(&first[0].rel), "B").unwrap();
        let modified = attach(root.path(), DIR, "e", &pb, false).unwrap();
        assert!(!modified[0].unchanged, "modified: {modified:?}");
        git_in(root.path(), &["add", "--", &first[0].rel]);
        let staged = attach(root.path(), DIR, "e", &pb, false).unwrap();
        assert!(!staged[0].unchanged, "staged modification: {staged:?}");
    }

    // bug 2026-11-25-minors-of-the-git-tracks-diff-fix-diff-takes-index-lock-a: the read-only
    // pre-check must not write `.git/index` (a refresh of a stale stat cache does, through
    // `index.lock`, and a peer's `git add` fails meanwhile).
    #[test]
    fn head_holds_unchanged_does_not_write_the_index_of_a_stale_stat_file() {
        let (_s, src) = sources(&[("a.pdf", "A")]);
        let root = tempfile::tempdir().unwrap();
        git_in(root.path(), &["init", "-q", "."]);
        let paths = check_sources(root.path(), &src).unwrap();
        let first = attach(root.path(), DIR, "e", &paths, false).unwrap();
        git_in(root.path(), &["add", "--", &first[0].rel]);
        commit_in(root.path());
        // Same bytes, other mtime: the stat cache of the index is stale.
        let file = std::fs::File::options()
            .write(true)
            .open(root.path().join(&first[0].rel))
            .unwrap();
        file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(60))
            .unwrap();
        drop(file);
        let index = root.path().join(".git/index");
        let before = std::fs::read(&index).unwrap();
        assert!(head_holds_unchanged(root.path(), &first[0].rel));
        assert_eq!(before, std::fs::read(&index).unwrap(), "index was written");
    }

    // HEAD holds A, the index holds B, the working copy is A again: a plain `git commit` records B.
    #[test]
    fn attach_of_a_file_with_another_version_staged_is_not_unchanged() {
        let (_s, src_a) = sources(&[("a.pdf", "A")]);
        let root = tempfile::tempdir().unwrap();
        git_in(root.path(), &["init", "-q", "."]);
        let pa = check_sources(root.path(), &src_a).unwrap();
        let first = attach(root.path(), DIR, "e", &pa, false).unwrap();
        git_in(root.path(), &["add", "--", &first[0].rel]);
        commit_in(root.path());
        let file = root.path().join(&first[0].rel);
        std::fs::write(&file, "B").unwrap();
        git_in(root.path(), &["add", "--", &first[0].rel]);
        std::fs::write(&file, "A").unwrap();
        let again = attach(root.path(), DIR, "e", &pa, false).unwrap();
        assert!(!again[0].unchanged, "staged B: {again:?}");
    }

    // A tracked file under a clean filter is compared as git stores it (CRLF to LF here).
    #[test]
    fn head_holds_unchanged_honours_eol_normalisation() {
        let root = tempfile::tempdir().unwrap();
        git_in(root.path(), &["init", "-q", "."]);
        std::fs::write(root.path().join(".gitattributes"), "*.txt text eol=lf\n").unwrap();
        std::fs::write(root.path().join("a.txt"), "x\r\ny\r\n").unwrap();
        git_in(root.path(), &["add", "--", ".gitattributes", "a.txt"]);
        commit_in(root.path());
        assert!(head_holds_unchanged(root.path(), "a.txt"));
        std::fs::write(root.path().join("a.txt"), "x\r\nz\r\n").unwrap();
        assert!(!head_holds_unchanged(root.path(), "a.txt"));
    }

    // The repository check runs in `plan_attach`: where git cannot answer, a file of the bytes
    // already there is taken as held (`unchanged`), as before git was asked.
    #[test]
    fn attach_outside_a_repository_takes_a_file_of_the_same_bytes_as_unchanged() {
        let (_s, src) = sources(&[("a.pdf", "A")]);
        let root = tempfile::tempdir().unwrap();
        assert!(!in_git_repo(root.path()));
        let paths = check_sources(root.path(), &src).unwrap();
        let first = attach(root.path(), DIR, "e", &paths, false).unwrap();
        assert!(!first[0].unchanged, "new file: {first:?}");
        let again = attach(root.path(), DIR, "e", &paths, false).unwrap();
        assert!(again[0].unchanged, "no repository: {again:?}");
    }

    // `rel` is relative to `root`, which may lie below the top of the repository: HEAD is read as
    // `HEAD:./<rel>`, not `HEAD:<rel>`.
    #[test]
    fn head_holds_unchanged_reads_rel_from_a_root_below_the_repository_top() {
        let top = tempfile::tempdir().unwrap();
        git_in(top.path(), &["init", "-q", "."]);
        let sub = top.path().join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("a.txt"), "A").unwrap();
        git_in(top.path(), &["add", "--", "sub/a.txt"]);
        commit_in(top.path());
        assert!(in_git_repo(&sub));
        assert!(head_holds_unchanged(&sub, "a.txt"));
        std::fs::write(sub.join("a.txt"), "B").unwrap();
        assert!(!head_holds_unchanged(&sub, "a.txt"));
    }

    // bug 2026-11-25-minors-of-the-lock-free-git-tracks-a-mode-or-type-change: same bytes, other
    // mode: a committed 100644 file made executable is not what HEAD holds.
    #[cfg(unix)]
    #[test]
    fn head_holds_unchanged_sees_a_mode_change_of_the_same_bytes() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        git_in(root.path(), &["init", "-q", "."]);
        std::fs::write(root.path().join("a.txt"), "x\n").unwrap();
        git_in(root.path(), &["add", "--", "a.txt"]);
        commit_in(root.path());
        assert!(head_holds_unchanged(root.path(), "a.txt"));
        let path = root.path().join("a.txt");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!head_holds_unchanged(root.path(), "a.txt"), "chmod +x");
        // The same file, committed executable: tracked again.
        git_in(root.path(), &["add", "--", "a.txt"]);
        commit_in(root.path());
        assert!(
            head_holds_unchanged(root.path(), "a.txt"),
            "committed 100755"
        );
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!head_holds_unchanged(root.path(), "a.txt"), "chmod -x");
    }

    // HEAD holds a symlink; the working copy is a regular file holding the link target: the blob
    // id is the same, the type is not.
    #[cfg(unix)]
    #[test]
    fn head_holds_unchanged_sees_a_symlink_replaced_by_a_regular_file() {
        let root = tempfile::tempdir().unwrap();
        git_in(root.path(), &["init", "-q", "."]);
        let path = root.path().join("a.txt");
        std::os::unix::fs::symlink("target", &path).unwrap();
        git_in(root.path(), &["add", "--", "a.txt"]);
        commit_in(root.path());
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, "target").unwrap();
        assert!(!head_holds_unchanged(root.path(), "a.txt"));
    }

    // The fail-safe: where git answered and `hash-object` then fails (a clean filter that exits
    // non-zero), the file counts as changed.
    #[test]
    fn head_holds_unchanged_counts_a_failing_clean_filter_as_changed() {
        let root = tempfile::tempdir().unwrap();
        git_in(root.path(), &["init", "-q", "."]);
        std::fs::write(root.path().join("a.txt"), "x\n").unwrap();
        git_in(root.path(), &["add", "--", "a.txt"]);
        commit_in(root.path());
        assert!(head_holds_unchanged(root.path(), "a.txt"));
        std::fs::write(root.path().join(".gitattributes"), "*.txt filter=x\n").unwrap();
        git_in(root.path(), &["config", "filter.x.clean", "false"]);
        git_in(root.path(), &["config", "filter.x.required", "true"]);
        assert!(!head_holds_unchanged(root.path(), "a.txt"));
    }

    // bug 2026-11-25-add-attach-labels-an-untracked-unchanged-file-committed: `unchanged` says
    // git holds the file, so an untracked file of the same bytes is not unchanged and is committed.
    #[test]
    fn attach_of_an_untracked_file_of_the_same_bytes_is_not_unchanged() {
        let (_s, src) = sources(&[("a.pdf", "A")]);
        let root = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| git_in(root.path(), args);
        git(&["init", "-q", "."]);
        let paths = check_sources(root.path(), &src).unwrap();
        attach(root.path(), DIR, "e", &paths, false).unwrap();
        let again = attach(root.path(), DIR, "e", &paths, false).unwrap();
        assert!(!again[0].unchanged, "untracked: {again:?}");
        git(&["add", "--", &again[0].rel]);
        commit_in(root.path());
        let tracked = attach(root.path(), DIR, "e", &paths, false).unwrap();
        assert!(tracked[0].unchanged, "tracked: {tracked:?}");
    }

    // mutation: a copy that fails after another was copied says nothing was written.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_copy_that_fails_after_another_says_something_is_written() {
        let (_s, src) = sources(&[("a.pdf", "A")]);
        let root = tempfile::tempdir().unwrap();
        // A regular file that opens and fails at its first read: the second copy fails.
        let raw = [src[0].clone(), "/proc/self/mem".to_string()];
        let paths = check_sources(root.path(), &raw).unwrap();
        let step = attach_step(root.path(), DIR, "e", &paths, false, &[], false);
        let failed = step.failed.as_ref().expect("the second copy fails");
        assert!(failed.reason.contains("copied before it"), "{failed:?}");
        assert!(step.wrote);
        // The first copy failing writes nothing.
        let root = tempfile::tempdir().unwrap();
        let raw = ["/proc/self/mem".to_string()];
        let paths = check_sources(root.path(), &raw).unwrap();
        let step = attach_step(root.path(), DIR, "e", &paths, false, &[], false);
        assert!(step.failed.is_some() && !step.wrote);
    }

    /// A repository whose `.gitignore` holds `.hidden/`, so that a hidden attach runs.
    fn hidden_repo() -> tempfile::TempDir {
        let d = repo();
        std::fs::write(d.path().join(".gitignore"), ".hidden/\n").unwrap();
        d
    }

    /// The hidden files of the contract of the entry's kind in these tests: a hidden attach of either
    /// writes its hash line.
    fn hides() -> Vec<String> {
        vec!["a.json".into(), "b.json".into()]
    }

    fn hash_rel() -> String {
        format!(
            "{DIR}/files/e/{}",
            crate::librarian::lifecycle::hashes::HASH_FILE
        )
    }

    fn hash_text(root: &Path) -> String {
        std::fs::read_to_string(root.join(hash_rel())).unwrap()
    }

    // mutation: attach_step copies a hidden file and writes no line for it.
    #[test]
    fn a_hidden_attach_writes_its_hash_line_in_files_k() {
        let (_s, src) = sources(&[("a.json", "A")]);
        let root = hidden_repo();
        let paths = check_sources(root.path(), &src).unwrap();
        let step = attach_step(root.path(), DIR, "e", &paths, true, &hides(), false);
        assert!(step.failed.is_none(), "{:?}", step.failed);
        let hex = crate::librarian::lifecycle::hashes::sha256_hex(b"A");
        assert_eq!(hash_text(root.path()), format!("{hex}  a.json\n"));
    }

    // mutation: a second attach rewrites the file with its own line alone.
    #[test]
    fn a_second_hidden_attach_keeps_the_first_line() {
        let (_s, src) = sources(&[("a.json", "A"), ("b.json", "B")]);
        let root = hidden_repo();
        let paths = check_sources(root.path(), &src).unwrap();
        assert!(
            attach_step(root.path(), DIR, "e", &paths[..1], true, &hides(), false)
                .failed
                .is_none()
        );
        assert!(
            attach_step(root.path(), DIR, "e", &paths[1..], true, &hides(), false)
                .failed
                .is_none()
        );
        let h = crate::librarian::lifecycle::hashes::sha256_hex;
        assert_eq!(
            hash_text(root.path()),
            format!("{}  a.json\n{}  b.json\n", h(b"A"), h(b"B"))
        );
    }

    // mutation: the line is written only for a file the call copied.
    #[test]
    fn reattaching_the_same_bytes_writes_a_missing_hash_line() {
        let (_s, src) = sources(&[("a.json", "A")]);
        let root = hidden_repo();
        let paths = check_sources(root.path(), &src).unwrap();
        attach_step(root.path(), DIR, "e", &paths, true, &hides(), false);
        std::fs::remove_file(root.path().join(hash_rel())).unwrap();
        let step = attach_step(root.path(), DIR, "e", &paths, true, &hides(), false);
        assert!(step.failed.is_none(), "{:?}", step.failed);
        let hex = crate::librarian::lifecycle::hashes::sha256_hex(b"A");
        assert_eq!(hash_text(root.path()), format!("{hex}  a.json\n"));
    }

    // mutation: the line is written for a file that is not hidden.
    #[test]
    fn an_unhidden_attach_writes_no_hash_line() {
        let (_s, src) = sources(&[("a.json", "A")]);
        let root = hidden_repo();
        let paths = check_sources(root.path(), &src).unwrap();
        let step = attach_step(root.path(), DIR, "e", &paths, false, &[], false);
        assert!(step.failed.is_none(), "{:?}", step.failed);
        let seen: Vec<String> = files_below(root.path())
            .into_iter()
            .filter(|f| !f.starts_with(".git/"))
            .collect();
        assert_eq!(seen, [".gitignore", &format!("{DIR}/files/e/a.json")]);
        assert!(step
            .committed()
            .iter()
            .all(|f| !f.ends_with("hidden.sha256")));
    }

    // mutation: the name is attachable, and a later hidden attach overwrites the file.
    #[test]
    fn attaching_a_file_named_hidden_sha256_is_refused() {
        let (_s, src) = sources(&[("hidden.sha256", "x")]);
        let root = hidden_repo();
        let why = check_sources(root.path(), &src).unwrap_err();
        assert!(
            why.reason.contains("hidden.sha256") && why.reason.contains("reserved"),
            "{why:?}"
        );
        assert!(!why.reason.contains('\n'), "one line: {why:?}");
    }

    // mutation: the hash file is pushed as hidden, so the commit line leaves it out.
    #[test]
    fn the_commit_line_names_hidden_sha256() {
        let (_s, src) = sources(&[("a.json", "A")]);
        let root = hidden_repo();
        let paths = check_sources(root.path(), &src).unwrap();
        let step = attach_step(root.path(), DIR, "e", &paths, true, &hides(), false);
        assert_eq!(step.committed(), [hash_rel()]);
        let (lines, _) = step.answer("k", "e", true, &no_guard());
        assert!(
            lines
                .iter()
                .any(|l| l.contains(&hash_rel()) && l.contains("git add")),
            "{lines:?}"
        );
    }

    // mutation: `unchanged` of the hash file is always false, so a no-op re-attach prints a git line.
    #[test]
    fn reattaching_after_head_holds_the_hash_file_leaves_it_unchanged() {
        let (_s, src) = sources(&[("a.json", "A")]);
        let root = hidden_repo();
        let paths = check_sources(root.path(), &src).unwrap();
        assert!(
            attach_step(root.path(), DIR, "e", &paths, true, &hides(), false)
                .failed
                .is_none()
        );
        git_in(root.path(), &["add", "--", &hash_rel()]);
        commit_in(root.path());
        let step = attach_step(root.path(), DIR, "e", &paths, true, &hides(), false);
        assert!(step.failed.is_none(), "{:?}", step.failed);
        assert!(step.committed().is_empty(), "{:?}", step.committed());
        let lines = attach_lines(&step.attached);
        assert!(lines.last().unwrap().ends_with("(unchanged)"), "{lines:?}");
    }

    // mutation: the hash file is read after the copy, so a corrupt one refuses with files copied.
    #[test]
    fn a_corrupt_hash_file_refuses_the_attach_and_copies_nothing() {
        let (_s, src) = sources(&[("a.json", "A")]);
        let root = hidden_repo();
        let corrupt = root.path().join(hash_rel());
        std::fs::create_dir_all(corrupt.parent().unwrap()).unwrap();
        std::fs::write(&corrupt, "not a line\n").unwrap();
        let paths = check_sources(root.path(), &src).unwrap();
        let step = attach_step(root.path(), DIR, "e", &paths, true, &hides(), false);
        let why = step.failed.as_ref().expect("refused");
        assert!(why.reason.contains("line 1"), "{why:?}");
        assert!(why.reason.ends_with("; nothing is copied"), "{why:?}");
        assert!(!step.wrote);
        assert!(!root.path().join(format!("{DIR}/.hidden/e/a.json")).exists());
        assert_eq!(hash_text(root.path()), "not a line\n");
        assert!(check_destinations(root.path(), DIR, "e", &paths, true, &hides()).is_err());
    }

    // mutation: reword `is not a list of hashes (` in `file_contract::read_hash_file`, or drop the
    // hint of the wrapper `read_hash_file` here.
    #[test]
    fn a_corrupt_hash_file_refusal_carries_the_fix_hint() {
        let (_s, src) = sources(&[("a.json", "A")]);
        let root = hidden_repo();
        let corrupt = root.path().join(hash_rel());
        std::fs::create_dir_all(corrupt.parent().unwrap()).unwrap();
        std::fs::write(&corrupt, "not a line\n").unwrap();
        let paths = check_sources(root.path(), &src).unwrap();
        let step = attach_step(root.path(), DIR, "e", &paths, true, &hides(), false);
        let why = step.failed.as_ref().expect("refused");
        assert_eq!(
            why.hint.as_deref(),
            Some(
                format!(
                    "fix the line, or run rm -- {} and attach again",
                    super::super::promote::quoted(&hash_rel())
                )
                .as_str()
            ),
            "{why:?}"
        );
    }

    // mutation: the attach answer names the state with a `hidden` bool, unlike `show`.
    #[test]
    fn the_attach_answer_names_each_file_by_the_state_show_uses() {
        let step = AttachStep {
            attached: vec![
                Attached {
                    rel: "d/.hidden/e/b.pdf".into(),
                    hidden: true,
                    unchanged: true,
                },
                Attached {
                    rel: "d/files/e/a.py".into(),
                    hidden: false,
                    unchanged: false,
                },
            ],
            gitignore: false,
            gitignore_dirty: false,
            failed: None,
            wrote: false,
        };
        let (_, fields) = step.answer("k", "e", false, &no_guard());
        assert_eq!(
            fields["attached"],
            json!([
                {"path": "d/.hidden/e/b.pdf", "state": "hidden", "unchanged": true},
                {"path": "d/files/e/a.py", "state": "committed", "unchanged": false},
            ])
        );
    }

    #[test]
    fn attach_of_other_bytes_to_an_existing_name_is_refused_and_copies_nothing() {
        let (_s, src) = sources(&[("first.txt", "1"), ("a.pdf", "new")]);
        let root = tempfile::tempdir().unwrap();
        let held = root.path().join(format!("{DIR}/files/e/a.pdf"));
        std::fs::create_dir_all(held.parent().unwrap()).unwrap();
        std::fs::write(&held, "old").unwrap();
        let paths = check_sources(root.path(), &src).unwrap();
        let why = attach(root.path(), DIR, "e", &paths, false).unwrap_err();
        assert!(
            why.reason
                .contains(&format!("{DIR}/files/e/a.pdf exists and holds other bytes")),
            "{why:?}"
        );
        assert_eq!(
            files_below(root.path()),
            [format!("{DIR}/files/e/a.pdf")],
            "the first source is not copied either"
        );
        assert_eq!(std::fs::read_to_string(&held).unwrap(), "old");
        // The way to replace it is one command, then the same attach.
        assert_eq!(
            why.hint.as_deref(),
            Some(&*format!(
                "to replace it, run rm -- {DIR}/files/e/a.pdf and attach again; or attach the file \
                 under another name"
            )),
            "{why:?}"
        );
    }

    #[test]
    fn check_sources_refuses_a_missing_path_a_folder_and_a_link_to_a_folder() {
        let (s, _) = sources(&[("dir/inside.txt", "x")]);
        let root = tempfile::tempdir().unwrap();
        let missing = s.path().join("nope.pdf").to_string_lossy().into_owned();
        let why = check_sources(root.path(), std::slice::from_ref(&missing)).unwrap_err();
        assert!(why.reason.contains(&missing), "{why:?}");
        assert!(why.reason.contains("no such file"), "{why:?}");

        let folder = s.path().join("dir").to_string_lossy().into_owned();
        let why = check_sources(root.path(), std::slice::from_ref(&folder)).unwrap_err();
        assert!(why.reason.contains(&folder), "{why:?}");
        assert!(why.reason.contains("is a folder"), "{why:?}");

        #[cfg(unix)]
        {
            let link = s.path().join("link");
            std::os::unix::fs::symlink(s.path().join("dir"), &link).unwrap();
            let link = link.to_string_lossy().into_owned();
            let why = check_sources(root.path(), std::slice::from_ref(&link)).unwrap_err();
            assert!(why.reason.contains(&link), "{why:?}");
            assert!(why.reason.contains("a link to a folder"), "{why:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_file_is_copied_as_its_bytes() {
        let (s, src) = sources(&[("real.pdf", "R")]);
        let link = s.path().join("scan.pdf");
        std::os::unix::fs::symlink(&src[0], &link).unwrap();
        let root = tempfile::tempdir().unwrap();
        let paths = check_sources(root.path(), &[link.to_string_lossy().into_owned()]).unwrap();
        let got = attach(root.path(), DIR, "e", &paths, false).unwrap();
        assert_eq!(
            got[0].rel,
            format!("{DIR}/files/e/scan.pdf"),
            "the name given"
        );
        let dest = root.path().join(&got[0].rel);
        assert!(
            !std::fs::symlink_metadata(&dest)
                .unwrap()
                .file_type()
                .is_symlink(),
            "a regular file, not a link"
        );
        assert_eq!(std::fs::read_to_string(dest).unwrap(), "R");
    }

    #[test]
    fn two_sources_of_one_name_and_other_bytes_are_refused_and_the_same_source_twice_is_one() {
        let (_s, src) = sources(&[("x/a.pdf", "1"), ("y/a.pdf", "2"), ("z/a.pdf", "1")]);
        let root = tempfile::tempdir().unwrap();
        let why = check_sources(root.path(), &[src[0].clone(), src[1].clone()]).unwrap_err();
        assert!(
            why.reason.contains(&src[0]) && why.reason.contains(&src[1]),
            "{why:?}"
        );
        assert!(why.reason.contains("a.pdf"), "{why:?}");
        // The same file twice, or two files of one name and the same bytes: taken once.
        let one = check_sources(
            root.path(),
            &[src[0].clone(), src[0].clone(), src[2].clone()],
        )
        .unwrap();
        assert_eq!(one.len(), 1, "{one:?}");
    }

    #[test]
    fn a_source_path_with_spaces_is_one_file() {
        let (_s, src) = sources(&[("my scans/the scan.pdf", "S")]);
        let root = tempfile::tempdir().unwrap();
        let paths = check_sources(root.path(), &src).unwrap();
        let got = attach(root.path(), DIR, "e", &paths, false).unwrap();
        assert_eq!(got[0].rel, format!("{DIR}/files/e/the scan.pdf"));
        assert_eq!(
            std::fs::read_to_string(root.path().join(&got[0].rel)).unwrap(),
            "S"
        );
    }

    #[test]
    fn a_relative_source_is_read_from_the_root_when_the_current_folder_lacks_it() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("only-at-root-7f3a.txt"), "r").unwrap();
        let raw = ["only-at-root-7f3a.txt".to_string()];
        let paths = check_sources(root.path(), &raw).unwrap();
        assert_eq!(paths, [root.path().join("only-at-root-7f3a.txt")]);
        // The answer says how it read the path, once per path.
        let twice = [raw[0].clone(), raw[0].clone()];
        assert_eq!(
            root_relative_notes(root.path(), &twice),
            [format!(
                "understood only-at-root-7f3a.txt as {} (relative to the project root)",
                crate::util::fs::to_forward_slash(&root.path().join("only-at-root-7f3a.txt"))
            )]
        );
        // An absolute path, or one the current folder holds, needs no note.
        let abs = [paths[0].to_string_lossy().into_owned()];
        assert!(root_relative_notes(root.path(), &abs).is_empty());
        assert!(root_relative_notes(root.path(), &["Cargo.toml".to_string()]).is_empty());
    }

    // `check` reads `**files/<k>/f**` as a link, so a promote that moves the folder rewrites it too.
    #[test]
    fn rewrite_file_links_follows_a_link_written_in_markdown_bold() {
        let out = rewrite_file_links(
            "**files/k/a.txt** and ***.hidden/k/b*** and x**files/k/c** and **files/k-2/d**",
            "docs/boxes/a/a",
            "k",
            "docs/boxes/b/b",
            "n",
        );
        assert_eq!(
            out,
            "**files/n/a.txt** and ***.hidden/n/b*** and x**files/k/c** and **files/k-2/d**"
        );
    }

    // What `rewrite_file_links` turns is what `check` reads: the output read back through
    // `unresolved_links` names no link of the old key, and every link of the new key.
    #[test]
    fn rewritten_links_are_read_back_by_check_as_links_of_the_new_key() {
        let body = "files/k/a.txt **files/k/b.txt** **docs/boxes/a/a/files/k/x** \
                    (**files/k/c**) and ***.hidden/k/d***";
        let both: HashSet<String> = ["k", "n"].map(String::from).into();
        let new_only: HashSet<String> = ["n"].map(String::from).into();
        let empty = tempfile::tempdir().unwrap();
        // The same text, unrewritten, names five links of the old key that are not on disk.
        let before = unresolved_links(body, "docs/boxes/a/a", &both, empty.path());
        assert_eq!(before.len(), 5, "{before:?}");

        let out = rewrite_file_links(body, "docs/boxes/a/a", "k", "docs/boxes/b/b", "n");
        // Nothing of the old key is left; the five links of the new key are read, and unresolved.
        let after = unresolved_links(&out, "docs/boxes/b/b", &both, empty.path());
        assert!(after.iter().all(|l| l.contains("/n/")), "{after:?}");
        assert_eq!(after.len(), 5, "{after:?}");
        // With the files there, every one resolves.
        let base = tempfile::tempdir().unwrap();
        for f in [
            "files/n/a.txt",
            "files/n/b.txt",
            "files/n/x",
            "files/n/c",
            ".hidden/n/d",
        ] {
            w(base.path(), f, "");
        }
        let resolved = unresolved_links(&out, "docs/boxes/b/b", &new_only, base.path());
        assert!(resolved.is_empty(), "{resolved:?}");
    }

    #[test]
    fn ensure_adds_no_second_line_when_a_subfolder_overrides_it() {
        let d = repo();
        std::fs::create_dir_all(d.path().join("docs")).unwrap();
        std::fs::write(d.path().join("docs/.gitignore"), "!.hidden/\n").unwrap();
        assert!(ensure_hidden_ignored(d.path(), DIR).unwrap());
        assert!(!ensure_hidden_ignored(d.path(), DIR).unwrap());
        assert_eq!(ignore_of(&d), ".hidden/\n", "one line, however many calls");
        assert!(!hidden_is_ignored(d.path(), DIR));
    }

    #[test]
    fn prepare_hidden_refuses_when_git_would_still_see_the_folder_and_names_the_override() {
        let d = repo();
        std::fs::create_dir_all(d.path().join("docs")).unwrap();
        std::fs::write(d.path().join("docs/.gitignore"), "!.hidden/\n").unwrap();
        let err = prepare_hidden(d.path(), DIR).unwrap_err();
        assert!(err.gitignore_changed, "{err:?}");
        let why = err.refusal;
        assert!(why.reason.contains("docs/.gitignore"), "{why:?}");
        assert!(why.reason.contains(&format!("{DIR}/.hidden/")), "{why:?}");
        let hint = why.hint.clone().unwrap();
        assert!(hint.contains("without --hidden"), "{hint}");
        assert!(
            hint.contains("this call added the line .hidden/ to .gitignore"),
            "{hint}"
        );
        // The line is there now: a second refusal says nothing of an added line.
        let again = prepare_hidden(d.path(), DIR).unwrap_err();
        assert!(!again.gitignore_changed, "{again:?}");
        assert!(
            !again
                .refusal
                .hint
                .clone()
                .unwrap()
                .contains("this call added"),
            "{again:?}"
        );
        // With the override gone it passes, and adds nothing.
        std::fs::remove_file(d.path().join("docs/.gitignore")).unwrap();
        assert!(!prepare_hidden(d.path(), DIR).unwrap());
    }

    #[test]
    fn check_hidden_uses_git_for_overrides_and_leaves_gitignore_untouched() {
        let d = repo();
        // Fresh repo: check_hidden passes without creating .gitignore.
        assert!(check_hidden(d.path(), DIR).is_ok());
        assert!(!d.path().join(".gitignore").exists());

        // Subfolder `!.hidden/` override: refused naming docs/.gitignore, root .gitignore absent.
        std::fs::create_dir_all(d.path().join("docs")).unwrap();
        std::fs::write(d.path().join("docs/.gitignore"), "!.hidden/\n").unwrap();
        let why = check_hidden(d.path(), DIR).unwrap_err();
        assert!(why.reason.contains("docs/.gitignore"), "{why:?}");
        assert!(!d.path().join(".gitignore").exists());
        assert!(!why.hint.unwrap_or_default().contains("this call added"));

        // Subfolder `!*` wildcard override: refused naming docs/.gitignore, root .gitignore absent.
        std::fs::write(d.path().join("docs/.gitignore"), "!*\n").unwrap();
        let why = check_hidden(d.path(), DIR).unwrap_err();
        assert!(why.reason.contains("docs/.gitignore"), "{why:?}");
        assert!(why.reason.contains("!*"), "{why:?}");
        assert!(!d.path().join(".gitignore").exists());

        // Harmless negations (`!.hidden-example/` and `!.hidden/keep`): git still ignores
        // `<dir>/.hidden/probe`, so check_hidden allows them and leaves root .gitignore absent.
        for pattern in ["!.hidden-example/\n", "!.hidden/keep\n"] {
            std::fs::write(d.path().join("docs/.gitignore"), pattern).unwrap();
            assert!(
                check_hidden(d.path(), DIR).is_ok(),
                "{pattern:?} should be allowed"
            );
            assert!(!d.path().join(".gitignore").exists());
        }
        std::fs::remove_file(d.path().join("docs/.gitignore")).unwrap();

        // Non-UTF-8 root `.gitignore`: handled verbatim without corrupting bytes.
        std::fs::write(d.path().join(".gitignore"), b"bad-\xff\n").unwrap();
        assert!(check_hidden(d.path(), DIR).is_ok());
        std::fs::write(d.path().join("docs/.gitignore"), "!*\n").unwrap();
        assert!(check_hidden(d.path(), DIR).is_err());
        assert_eq!(
            std::fs::read(d.path().join(".gitignore")).unwrap(),
            b"bad-\xff\n"
        );
        std::fs::remove_file(d.path().join("docs/.gitignore")).unwrap();
        std::fs::remove_file(d.path().join(".gitignore")).unwrap();

        // Directory `.gitignore`: refused cleanly without blaming a subfolder override.
        std::fs::create_dir(d.path().join(".gitignore")).unwrap();
        let why = check_hidden(d.path(), DIR).unwrap_err();
        assert!(why.reason.contains(".gitignore is a directory"), "{why:?}");
        assert!(!why.reason.contains("subfolder"), "{why:?}");
        std::fs::remove_dir(d.path().join(".gitignore")).unwrap();

        // Symlink `.gitignore`: refused cleanly naming the link, target untouched.
        #[cfg(unix)]
        {
            let target = d.path().join("real-ignore");
            std::fs::write(&target, "target/\n").unwrap();
            std::os::unix::fs::symlink(&target, d.path().join(".gitignore")).unwrap();
            let why = check_hidden(d.path(), DIR).unwrap_err();
            assert!(
                why.reason
                    .contains(".gitignore is a link, which git does not read"),
                "{why:?}"
            );
            assert!(!why.reason.contains("subfolder"), "{why:?}");
            assert_eq!(std::fs::read_to_string(&target).unwrap(), "target/\n");
        }
    }

    #[test]
    fn rewrite_file_links_changes_only_the_exact_prefix() {
        let r = |s: &str| rewrite_file_links(s, "docs/boxes/s/s", "k", "docs/boxes/t/t", "n");
        assert_eq!(r("files/k/a.pdf"), "files/n/a.pdf");
        assert_eq!(r(".hidden/k/b"), ".hidden/n/b");
        for same in [
            "files/k-2/a.pdf",
            "files/kk/a.pdf",
            "files/<k>/x",
            "files/k",
            ".hidden/k-2/b",
            "https://x/files/k/a",
            "docs/files/k/a",
            "myfiles/k/a",
            "x.hidden/k/b",
        ] {
            assert_eq!(r(same), same, "{same}");
        }
        // A link begins where `check` reads one: after whitespace, a bracket, a quote or a backtick.
        assert_eq!(
            r(
                "See files/k/a.py, [scan](.hidden/k/s%20b.pdf) and `files/k/sub/c`.\n\
               (files/k/d) <files/k/e> \"files/k/f\" 'files/k/g'\nfiles/k/h files/k-2/i"
            ),
            "See files/n/a.py, [scan](.hidden/n/s%20b.pdf) and `files/n/sub/c`.\n\
             (files/n/d) <files/n/e> \"files/n/f\" 'files/n/g'\nfiles/n/h files/k-2/i"
        );
    }

    #[test]
    fn rewrite_file_links_follows_the_box_dir_form_that_check_reads() {
        // `check` reads `<dir>/files/<key>/…` as a link of the box; a promotion turns it as well.
        assert_eq!(
            rewrite_file_links(
                "see docs/boxes/s/s/files/k/a.py and [x](docs/boxes/s/s/.hidden/k/b)",
                "docs/boxes/s/s",
                "k",
                "docs/boxes/t/t",
                "n"
            ),
            "see docs/boxes/t/t/files/n/a.py and [x](docs/boxes/t/t/.hidden/n/b)"
        );
        // Another box folder, or another key, stays.
        let same = "docs/boxes/o/o/files/k/a docs/boxes/s/s/files/k-2/a";
        assert_eq!(
            rewrite_file_links(same, "docs/boxes/s/s", "k", "docs/boxes/t/t", "n"),
            same
        );
    }

    /// `w(root, rel, text)`: write the file `rel` below `root`.
    fn w(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    const FROM: &str = "docs/boxes/s/s";
    const TO: &str = "docs/boxes/t/t";

    #[test]
    fn move_entry_files_moves_both_folders_and_keeps_each_state() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        w(root, &format!("{FROM}/files/k/a.py"), "A");
        w(root, &format!("{FROM}/files/k/sub/c.txt"), "C");
        w(root, &format!("{FROM}/.hidden/k/b.pdf"), "B");
        w(root, &format!("{FROM}/files/k-2/x"), "X");
        let moved = move_entry_files(root, FROM, "k", TO, "n").unwrap();
        let pair = |old: &str, new: &str| (format!("{FROM}/{old}"), format!("{TO}/{new}"));
        assert_eq!(
            moved,
            [
                pair(".hidden/k/b.pdf", ".hidden/n/b.pdf"),
                pair("files/k/a.py", "files/n/a.py"),
                pair("files/k/sub/c.txt", "files/n/sub/c.txt"),
            ]
        );
        assert_eq!(
            files_below(&root.join(TO)),
            [".hidden/n/b.pdf", "files/n/a.py", "files/n/sub/c.txt"]
        );
        assert_eq!(
            std::fs::read_to_string(root.join(TO).join("files/n/sub/c.txt")).unwrap(),
            "C"
        );
        // The folder of another entry stays, and an emptied `.hidden/` goes.
        assert_eq!(files_below(&root.join(FROM)), ["files/k-2/x"]);
        assert!(!root.join(FROM).join(".hidden").exists());
        // Moved already: nothing to move, and no error.
        assert_eq!(move_entry_files(root, FROM, "k", TO, "n").unwrap(), []);
    }

    #[test]
    fn move_entry_files_refuses_other_bytes_at_the_destination_and_moves_nothing() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        w(root, &format!("{FROM}/files/k/a.py"), "A");
        w(root, &format!("{FROM}/.hidden/k/b"), "B");
        w(root, &format!("{TO}/files/n/a.py"), "other");
        let e = move_entry_files(root, FROM, "k", TO, "n").unwrap_err();
        assert!(e.to_string().contains(&format!("{TO}/files/n/a.py")), "{e}");
        assert_eq!(
            files_below(&root.join(FROM)),
            [".hidden/k/b", "files/k/a.py"],
            "nothing moved"
        );
        assert_eq!(files_below(&root.join(TO)), ["files/n/a.py"]);
        // The same bytes are no conflict: the folder is merged and the source copy goes.
        w(root, &format!("{TO}/files/n/a.py"), "A");
        assert_eq!(move_entry_files(root, FROM, "k", TO, "n").unwrap().len(), 2);
        assert_eq!(files_below(&root.join(TO)), [".hidden/n/b", "files/n/a.py"]);
        assert_eq!(files_below(&root.join(FROM)), Vec::<String>::new());
    }

    #[test]
    fn move_entry_files_names_the_path_it_cannot_read_and_keeps_the_conflicts() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        w(root, &format!("{FROM}/files/k/a.py"), "A");
        w(root, &format!("{FROM}/.hidden/k/c"), "C");
        w(root, &format!("{TO}/.hidden/n/c"), "other c");
        // `files/n` is no folder, so the destination of `a.py` cannot be looked at.
        w(root, &format!("{TO}/files/n"), "not a folder");
        let e = move_entry_files(root, FROM, "k", TO, "n").unwrap_err();
        let text = e.to_string();
        assert!(text.contains(&format!("{TO}/files/n/a.py")), "{text}");
        assert!(text.contains(&format!("{TO}/.hidden/n/c")), "{text}");
        assert_eq!(
            files_below(&root.join(FROM)),
            [".hidden/k/c", "files/k/a.py"],
            "nothing moved"
        );
    }

    #[test]
    fn move_entry_files_names_every_conflicting_destination_and_moves_nothing() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        w(root, &format!("{FROM}/files/k/a.py"), "A");
        w(root, &format!("{FROM}/files/k/b.py"), "B");
        w(root, &format!("{FROM}/.hidden/k/c"), "C");
        w(root, &format!("{TO}/files/n/a.py"), "other a");
        w(root, &format!("{TO}/files/n/b.py"), "other b");
        w(root, &format!("{TO}/.hidden/n/c"), "C");
        let e = move_entry_files(root, FROM, "k", TO, "n").unwrap_err();
        let text = e.to_string();
        // Both files of other bytes are named, so clearing the first does not leave a surprise; the
        // one of the same bytes is no conflict.
        assert!(text.contains(&format!("{TO}/files/n/a.py")), "{text}");
        assert!(text.contains(&format!("{TO}/files/n/b.py")), "{text}");
        assert!(!text.contains(&format!("{TO}/.hidden/n/c")), "{text}");
        assert_eq!(
            files_below(&root.join(FROM)),
            [".hidden/k/c", "files/k/a.py", "files/k/b.py"],
            "nothing moved"
        );
    }

    // mutation: count a `!` row of `git check-ignore -v` as an ignoring rule.
    #[test]
    fn refuse_ignored_passes_a_path_a_negated_rule_unignores() {
        let d = repo();
        std::fs::write(d.path().join(".gitignore"), "*.log\n!keep.log\n").unwrap();
        let dest = |name: &str| format!("{DIR}/files/k/{name}");
        assert!(refuse_ignored(d.path(), &[dest("keep.log")], "i", "n").is_ok());
        let r =
            refuse_ignored(d.path(), &[dest("keep.log"), dest("other.log")], "i", "n").unwrap_err();
        assert!(r.reason.contains("other.log (.gitignore:1:*.log)"), "{r:?}");
        assert!(!r.reason.contains("keep.log"), "{r:?}");
    }

    // mutation: write every path to stdin before reading stdout (both pipes fill and it hangs).
    #[test]
    fn refuse_ignored_reads_while_it_writes_so_thousands_of_paths_finish() {
        let d = repo();
        std::fs::write(d.path().join(".gitignore"), "*.log\n").unwrap();
        let dests: Vec<String> = (0..20_000)
            .map(|i| format!("{DIR}/files/k/a-rather-long-file-name-that-fills-the-pipe-{i}.log"))
            .collect();
        let root = d.path().to_path_buf();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let r = refuse_ignored(&root, &dests, "i", "n");
            let _ = tx.send(r.map_err(|r| r.reason.matches(".log (").count()));
        });
        let got = rx
            .recv_timeout(std::time::Duration::from_secs(60))
            .expect("refuse_ignored finishes on 20000 paths");
        assert_eq!(got, Err(20_000));
    }

    // ---- the file contract of the readme, through `check` ----

    fn contract_readme(statuses: &str, required: &str, hidden: &str) -> String {
        format!(
            "---\ntitle: C\nlifetime: ledger\nentry_kinds: [case]\nstatuses: {{new: open, labelled: deferred, gone: terminal}}\ninitial_status: new\nfiles:\n  case:\n{statuses}    required: [{required}]\n    hidden: [{hidden}]\n---\nBody.\n"
        )
    }

    fn put(d: &tempfile::TempDir, rel: &str, text: &str) {
        let p = d.path().join("docs/boxes/c/c").join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// A box `c` whose readme is `readme`, and a `.gitignore` that ignores `.hidden/`.
    fn contract_box(readme: &str) -> tempfile::TempDir {
        let d = repo();
        std::fs::write(d.path().join(".gitignore"), ".hidden/\n").unwrap();
        put(&d, "readme.md", readme);
        d
    }

    fn case_entry(d: &tempfile::TempDir, name: &str, status: &str, extra: &str) {
        let closed = if status == "gone" {
            "closed: 2026-11-10\n"
        } else {
            ""
        };
        put(
            d,
            &format!("{name}.md"),
            &format!(
                "---\nentry_kind: case\ntitle: t\nstatus: {status}\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n{closed}{extra}---\n"
            ),
        );
    }

    fn hashed(d: &tempfile::TempDir, key: &str, lines: &[(&str, &str)]) {
        let text: String = lines
            .iter()
            .map(|(n, c)| format!("{}  {n}\n", hashes::sha256_hex(c.as_bytes())))
            .collect();
        put(d, &format!("files/{key}/hidden.sha256"), &text);
    }

    fn report(d: &tempfile::TempDir) -> FileReport {
        let loaded = crate::librarian::lifecycle::collection::load_collection_dir(
            d.path(),
            "docs/boxes/c/c",
        )
        .unwrap();
        file_report(d.path(), &loaded)
    }

    const LABELLED: &str = "    statuses: [labelled]\n";

    #[test]
    fn check_reports_one_finding_per_broken_entry_and_exits_1() {
        let d = contract_box(&contract_readme(LABELLED, "a.json, v.txt", "a.json"));
        for k in ["k1", "k2", "k3"] {
            case_entry(&d, k, "labelled", "");
        }
        // k1 lacks the visible file; k2 has a hidden file nobody hashed; k3 is whole.
        put(&d, ".hidden/k1/a.json", "[]");
        hashed(&d, "k1", &[("a.json", "[]")]);
        put(&d, "files/k2/v.txt", "v");
        put(&d, ".hidden/k2/a.json", "[]");
        put(&d, "files/k3/v.txt", "v");
        put(&d, ".hidden/k3/a.json", "[]");
        hashed(&d, "k3", &[("a.json", "[]")]);
        let mut out = Vec::new();
        let o = crate::cli::boxes::check::check_box(
            Err("none"),
            &crate::librarian::kg::repo_graph::RepoGraph::new(d.path()),
            "c",
            false,
            &[],
            &mut out,
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(o.code, 1, "{text}");
        let f = report(&d).findings;
        assert_eq!(f.len(), 2, "{f:?}");
        assert!(f.iter().any(|l| l.contains("files/k1/v.txt")), "{f:?}");
        assert!(
            f.iter()
                .any(|l| l.contains("k2/a.json") && l.contains("no line")),
            "{f:?}"
        );
        assert!(!f.iter().any(|l| l.contains("k3")), "{f:?}");
        assert!(text.contains("files/k1/v.txt"), "check prints it: {text}");
    }

    #[test]
    fn check_notes_the_hidden_files_it_could_not_verify() {
        let d = contract_box(&contract_readme(
            LABELLED,
            "a.json, b.json",
            "a.json, b.json",
        ));
        for k in ["e1", "e2"] {
            case_entry(&d, k, "labelled", "");
        }
        put(&d, ".hidden/e2/a.json", "[]");
        hashed(&d, "e2", &[("a.json", "[]")]);
        let r = report(&d);
        assert_eq!(r.findings, Vec::<String>::new());
        assert_eq!(
            r.notes,
            ["3 hidden files of 2 entries are not on this clone; their hashes were not verified"]
        );
        let mut out = Vec::new();
        let o = crate::cli::boxes::check::check_box(
            Err("none"),
            &crate::librarian::kg::repo_graph::RepoGraph::new(d.path()),
            "c",
            false,
            &[],
            &mut out,
        )
        .unwrap();
        assert_eq!(o.code, 0, "{}", String::from_utf8_lossy(&out));
        // Singular.
        std::fs::remove_dir_all(d.path().join("docs/boxes/c/c/.hidden/e2")).unwrap();
        std::fs::remove_file(d.path().join("docs/boxes/c/c/e2.md")).unwrap();
        std::fs::remove_dir_all(d.path().join("docs/boxes/c/c/files/e2")).unwrap();
        put(
            &d,
            "readme.md",
            &contract_readme(LABELLED, "a.json", "a.json"),
        );
        assert_eq!(
            report(&d).notes,
            ["1 hidden file of 1 entry is not on this clone; its hash was not verified"]
        );
    }

    /// `promote` moves the files of its source to the target and closes the source as `promoted`, so
    /// the files the contract requires are no longer there: `check` must not judge that entry.
    // mutation: drop the `promoted` skip of the contract loop in `file_report`.
    #[test]
    fn check_does_not_judge_a_promoted_entry_against_the_contract() {
        let readme = contract_readme("", "a.py", "")
            .replace("gone: terminal}", "gone: terminal, promoted: terminal}");
        let d = contract_box(&readme);
        put(
            &d,
            "p1.md",
            "---\nentry_kind: case\ntitle: t\nstatus: promoted\nstatus_since: 2026-11-10\ncreated: 2026-11-10\nclosed: 2026-11-10\n---\n",
        );
        // A live entry of the same kind that lacks the file is still reported: the skip is the
        // `promoted` status, not the kind.
        case_entry(&d, "k1", "new", "");
        let f = report(&d).findings;
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].contains("files/k1/a.py"), "{f:?}");
    }

    // mutation: `check` passes an entry whose contract-hidden file is committed in `files/<key>/`.
    #[test]
    fn check_reports_a_committed_copy_of_a_hidden_file() {
        let d = contract_box(&contract_readme(LABELLED, "a.json", "a.json"));
        case_entry(&d, "k", "labelled", "");
        put(&d, "files/k/a.json", "[]");
        let r = report(&d);
        assert_eq!(
            r.findings,
            ["docs/boxes/c/c/files/k/a.json: committed although the contract hides it; attach it with --hidden, then `git rm` it"]
        );
        assert!(r.notes.is_empty(), "not counted as absent: {:?}", r.notes);
    }

    #[test]
    fn a_hidden_sha256_file_is_not_reported_as_an_unknown_file() {
        let d = contract_box(&contract_readme(LABELLED, "v.txt", ""));
        case_entry(&d, "k", "labelled", "");
        put(&d, "files/k/v.txt", "v");
        put(&d, "files/k/hidden.sha256", "");
        assert_eq!(report(&d), FileReport::default());
    }

    #[test]
    fn an_entry_whose_status_is_not_in_statuses_is_not_checked() {
        let d = contract_box(&contract_readme(LABELLED, "v.txt", ""));
        case_entry(&d, "k", "new", "");
        assert_eq!(report(&d), FileReport::default());
        case_entry(&d, "k", "labelled", "");
        assert_eq!(report(&d).findings.len(), 1);
        // No `statuses` key: every status is checked.
        put(&d, "readme.md", &contract_readme("", "v.txt", ""));
        case_entry(&d, "k", "new", "");
        assert_eq!(report(&d).findings.len(), 1);
    }

    #[test]
    fn an_archived_entry_is_not_checked() {
        let d = contract_box(&contract_readme("", "v.txt", ""));
        case_entry(&d, "k", "gone", "archived: 2026-11-11\n");
        assert_eq!(report(&d), FileReport::default());
        case_entry(&d, "k", "gone", "");
        assert_eq!(report(&d).findings.len(), 1);
    }
}
