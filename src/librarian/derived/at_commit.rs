//! Documents as a commit holds them, read from git.
//!
//! `state_at` and `workspace_state_at` answer about a past commit from the blob git holds at that
//! commit, parsed by the `parse_document` the derived index uses: no catalog event is replayed and
//! the working tree is never read, so a repository with no working tree (a bare clone) answers
//! too. The file selection is [`scan_commit`]'s and nothing here writes a second one.

use super::build::{
    is_entry_frontmatter, key_space_from_commit, parse_document, rules_from_commit, ParsedDocument,
};
use super::scan::{entry_at, scan_commit, EntryAt};
use crate::librarian::classify::CompiledRule;
use crate::librarian::lifecycle::entry::parse_entry;
use crate::librarian::lifecycle::log::LogItem;
use crate::librarian::tools::LibrarianRecoverableError;

/// The commit a past state is read at, and its time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cutoff {
    pub commit: git2::Oid,
    /// The committer time of the commit, in milliseconds since the epoch.
    pub time_ms: i64,
}

/// How a caller names the cutoff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutoffSpec<'a> {
    /// A hash prefix.
    Commit(&'a str),
    /// A time, in milliseconds since the epoch.
    TimestampMs(i64),
}

/// What a path holds at a commit.
#[derive(Debug, Clone, PartialEq)]
pub enum AtCommit {
    Document(Box<ParsedDocument>),
    /// The commit has no entry at the path.
    Absent,
    /// An entry that is not a document, and why.
    NotADocument(&'static str),
}

/// The commit a past state is read at (E4b2-R7): a hash prefix of at least four hexadecimal
/// characters that names one commit reachable from `HEAD`, or the newest first-parent commit of
/// `HEAD` at or before a time. Every refusal is a recoverable one that names no path.
pub fn resolve_cutoff(repo: &git2::Repository, spec: CutoffSpec<'_>) -> anyhow::Result<Cutoff> {
    resolve_located(repo, spec).map(|located| located.cutoff)
}

/// [`resolve_cutoff`], with the first-parent position of the cutoff when the resolution walked
/// the line to it (a time), so [`Located::position`] does not walk it again.
pub fn resolve_located(repo: &git2::Repository, spec: CutoffSpec<'_>) -> anyhow::Result<Located> {
    let head = head_commit(repo)?;
    match spec {
        CutoffSpec::Commit(prefix) => Ok(Located {
            cutoff: cutoff_by_prefix(repo, &head, prefix)?,
            walked_pos: None,
        }),
        CutoffSpec::TimestampMs(ms) => cutoff_by_time(head, ms),
    }
}

/// A resolved cutoff, and its first-parent position from `HEAD` when the resolution already
/// walked the line to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Located {
    pub cutoff: Cutoff,
    /// The position the time walk found the cutoff at; `None` for a hash prefix, which walks
    /// no line.
    walked_pos: Option<i64>,
}

impl Located {
    /// The cutoff's [`cutoff_position`], walking the first-parent line only when the resolution
    /// did not.
    pub fn position(&self, repo: &git2::Repository) -> anyhow::Result<Option<i64>> {
        match self.walked_pos {
            Some(pos) => Ok(Some(pos)),
            None => cutoff_position(repo, &self.cutoff),
        }
    }
}

/// The fewest characters of a commit hash that a `commit` spec may give.
const MIN_PREFIX: usize = 4;
/// The characters of a candidate commit id a refusal names.
const SHORT_ID: usize = 7;

const BAD_COMMIT_SPEC: &str = "a commit is a hash prefix of at least 4 hexadecimal characters \
    (a branch, a tag and a name such as HEAD~2 are not accepted); pass a hash prefix, or \
    `timestamp` to read the state at a time instead";

/// A recoverable refusal for a git failure: git2's class and code, never its message (which can
/// name a path outside the checkout).
fn git_refusal(what: &str, e: &git2::Error) -> anyhow::Error {
    LibrarianRecoverableError::new(format!(
        "git cannot {what} (git2 error class {:?}, code {:?}); repair the repository, then retry",
        e.class(),
        e.code()
    ))
}

fn head_commit(repo: &git2::Repository) -> anyhow::Result<git2::Commit<'_>> {
    match repo.head() {
        Ok(head) => head
            .peel_to_commit()
            .map_err(|e| git_refusal("read the commit of HEAD", &e)),
        Err(e)
            if matches!(
                e.code(),
                git2::ErrorCode::UnbornBranch | git2::ErrorCode::NotFound
            ) =>
        {
            Err(LibrarianRecoverableError::new(
                "this checkout has no commit yet, so there is no past state to read",
            ))
        }
        Err(e) => Err(git_refusal("read HEAD", &e)),
    }
}

/// Whether the hex digits `nibbles` (each 0..16) start the id `oid`.
fn oid_starts_with(oid: &git2::Oid, nibbles: &[u8]) -> bool {
    let bytes = oid.as_bytes();
    nibbles.iter().enumerate().all(|(i, nibble)| {
        let byte = bytes[i / 2];
        let have = if i % 2 == 0 { byte >> 4 } else { byte & 0x0f };
        have == *nibble
    })
}

fn cutoff_of_commit(repo: &git2::Repository, id: git2::Oid) -> anyhow::Result<Cutoff> {
    let commit = repo
        .find_commit(id)
        .map_err(|e| git_refusal("read the commit", &e))?;
    Ok(Cutoff {
        commit: id,
        time_ms: commit.time().seconds() * 1000,
    })
}

fn cutoff_by_prefix(
    repo: &git2::Repository,
    head: &git2::Commit,
    spec: &str,
) -> anyhow::Result<Cutoff> {
    let prefix = spec.to_ascii_lowercase();
    // A full hash is 40 characters. Only a valid prefix is ever echoed back.
    if !(MIN_PREFIX..=40).contains(&prefix.len()) || !prefix.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(LibrarianRecoverableError::new(BAD_COMMIT_SPEC));
    }
    let nibbles: Vec<u8> = prefix
        .bytes()
        .filter_map(|b| (b as char).to_digit(16).map(|d| d as u8))
        .collect();
    // `revparse_single` names no candidate of an ambiguous prefix and takes ref names: the object
    // database answers instead. A prefix that starts one object takes one lookup; one that starts
    // several lists the objects, to keep the commits and name two of them. Objects that are no
    // commit do not count.
    let odb = repo
        .odb()
        .map_err(|e| git_refusal("open the object database", &e))?;
    let short =
        git2::Oid::from_str(&prefix).map_err(|e| git_refusal("read the hash prefix", &e))?;
    let is_commit =
        |oid: &git2::Oid| matches!(odb.read_header(*oid), Ok((_, git2::ObjectType::Commit)));
    let found: Vec<git2::Oid> = match odb.exists_prefix(short, prefix.len()) {
        Ok(oid) => [oid].into_iter().filter(is_commit).collect(),
        Err(e) if e.code() == git2::ErrorCode::NotFound => Vec::new(),
        Err(e) if e.code() == git2::ErrorCode::Ambiguous => {
            #[cfg(test)]
            tests::PREFIX_SCANS.with(|n| n.set(n.get() + 1));
            let mut found: Vec<git2::Oid> = Vec::new();
            odb.foreach(|oid| {
                if oid_starts_with(oid, &nibbles) && is_commit(oid) {
                    found.push(*oid);
                }
                true
            })
            .map_err(|e| git_refusal("list the commits", &e))?;
            // A commit held loose and packed (or by an alternate) is listed once per place.
            found.sort();
            found.dedup();
            found
        }
        Err(e) => return Err(git_refusal("look up the hash prefix", &e)),
    };
    match found.as_slice() {
        [] => Err(LibrarianRecoverableError::new(format!(
            "no commit starts with {prefix}; pass the hash prefix of a commit in the history of \
             HEAD, or `timestamp` to read the state at a time instead"
        ))),
        [id] => {
            let reachable = *id == head.id()
                || repo
                    .graph_descendant_of(head.id(), *id)
                    .map_err(|e| git_refusal("walk the history of HEAD", &e))?;
            if !reachable {
                return Err(LibrarianRecoverableError::new(format!(
                    "commit {} is not reachable from HEAD; pass a commit in the history of HEAD, \
                     or `timestamp` to read the state at a time instead",
                    &id.to_string()[..SHORT_ID]
                )));
            }
            cutoff_of_commit(repo, *id)
        }
        [first, second, ..] => Err(LibrarianRecoverableError::new(format!(
            "{prefix} starts more than one commit (for example {} and {}); pass more characters \
             of the hash",
            &first.to_string()[..SHORT_ID],
            &second.to_string()[..SHORT_ID]
        ))),
    }
}

fn cutoff_by_time(head: git2::Commit, ms: i64) -> anyhow::Result<Located> {
    let found = first_parent_find(head, |commit, pos| {
        let time_ms = commit.time().seconds() * 1000;
        (time_ms <= ms).then_some(Located {
            cutoff: Cutoff {
                commit: commit.id(),
                time_ms,
            },
            walked_pos: Some(pos),
        })
    })?;
    found.map_err(|oldest_ms| {
        LibrarianRecoverableError::new(format!(
            "no commit in the first-parent history of HEAD is at or before that time; the \
             oldest is at {oldest_ms} ms since the epoch"
        ))
    })
}

/// Walk the first-parent line from `head` (position 0), giving `found` each commit and its
/// position, until it gives a value: `Ok(value)`. When the line ends first (a root commit, or a
/// shallow boundary, where libgit2 reports no parent), `Err` with the last commit's committer time
/// in milliseconds. A parent git cannot read is a refusal.
fn first_parent_find<T>(
    head: git2::Commit<'_>,
    mut found: impl FnMut(&git2::Commit<'_>, i64) -> Option<T>,
) -> anyhow::Result<Result<T, i64>> {
    let mut current = head;
    let mut pos = 0_i64;
    loop {
        if let Some(value) = found(&current, pos) {
            return Ok(Ok(value));
        }
        // The first parent is the chain a merge sits on; a shallow boundary has no parent here.
        if current.parent_count() == 0 {
            return Ok(Err(current.time().seconds() * 1000));
        }
        current = current
            .parent(0)
            .map_err(|e| git_refusal("walk the history of HEAD", &e))?;
        pos += 1;
    }
}

/// The commit of `cutoff`, or a refusal when git cannot read it.
fn cutoff_commit<'r>(
    repo: &'r git2::Repository,
    cutoff: &Cutoff,
) -> anyhow::Result<git2::Commit<'r>> {
    repo.find_commit(cutoff.commit)
        .map_err(|e| git_refusal("read the commit of the cutoff", &e))
}

/// What `rel_path` holds at the cutoff commit, selected as [`scan_commit`] selects: only a path
/// ending in `.md` (the extension compared case-sensitively, so `NOTES.MD` is absent) can be a
/// document, and the cutoff commit's own key space excludes what it excludes, bytes undecoded.
/// A path with an empty component is no tree path and is absent.
///
/// One departure, for the caller that must say why a path it was asked about is no document: a
/// directory or a submodule at a `.md` path is `NotADocument`, where the scan lists nothing.
///
/// A git failure (a missing or unreadable object) is a recoverable refusal that carries git2's
/// class and code and no message, so no path.
pub fn document_at(
    repo: &git2::Repository,
    cutoff: &Cutoff,
    rel_path: &str,
    rules: &[CompiledRule],
) -> anyhow::Result<AtCommit> {
    Ok(
        match text_at(repo, cutoff, rel_path, "read the document")? {
            TextAt::Absent => AtCommit::Absent,
            TextAt::NotADocument(why) => AtCommit::NotADocument(why),
            TextAt::Text(text) => {
                AtCommit::Document(Box::new(parse_document(rel_path, &text, rules)))
            }
        },
    )
}

/// What [`text_at`] finds at a path: the text of a document, or why there is none.
enum TextAt {
    Text(String),
    Absent,
    NotADocument(&'static str),
}

/// The text `rel_path` holds at the cutoff commit, selected as [`document_at`] documents. A git
/// failure is a refusal that says the read failed to `what`, with git2's class and code only.
fn text_at(
    repo: &git2::Repository,
    cutoff: &Cutoff,
    rel_path: &str,
    what: &str,
) -> anyhow::Result<TextAt> {
    if !rel_path.ends_with(".md") || rel_path.split('/').any(str::is_empty) {
        return Ok(TextAt::Absent);
    }
    let read = || -> anyhow::Result<TextAt> {
        let commit = cutoff_commit(repo, cutoff)?;
        let space = key_space_from_commit(repo, &commit)?;
        Ok(match entry_at(repo, &commit, rel_path)? {
            EntryAt::Absent => TextAt::Absent,
            EntryAt::NotBlob => TextAt::NotADocument(NOT_A_REGULAR_FILE),
            // The scan checks the key space before it looks at the entry's mode or bytes.
            _ if space.is_outside(rel_path) => TextAt::NotADocument(OUTSIDE_KEY_SPACE),
            EntryAt::Symlink => TextAt::NotADocument(NOT_A_REGULAR_FILE),
            EntryAt::NotUtf8 => TextAt::NotADocument(NOT_UTF8),
            EntryAt::Text(text) => TextAt::Text(text),
        })
    };
    read().map_err(|e| no_git_message(what, e))
}

/// The `log` of the entry document at `rel_path`, oldest first, as `lifecycle::entry::parse_entry`
/// reads it (E4b2-R6): the entry carries its own status history, because a squash merge erases the
/// commits git would hold it in. The log is read from the document's current blob, at `HEAD`,
/// whose items cover every past date; when `HEAD` holds no text at `rel_path` (the document was
/// renamed or deleted, or the path holds no regular UTF-8 file there), from the blob at the cutoff
/// commit. Each blob is selected as [`document_at`] selects it, with its own commit's key space.
///
/// `None` when the blob read holds no entry log: no text at either commit, a document that is no
/// entry document or whose entry frontmatter does not parse (the build's `EntryDoc` rule), or an
/// entry with no `log` items. A git failure is a refusal as for [`document_at`].
pub(crate) fn entry_log_at(
    repo: &git2::Repository,
    cutoff: &Cutoff,
    rel_path: &str,
) -> anyhow::Result<Option<Vec<LogItem>>> {
    const WHAT: &str = "read the entry log";
    let head = head_commit(repo)?;
    let at_head = Cutoff {
        commit: head.id(),
        time_ms: head.time().seconds() * 1000,
    };
    let text = match text_at(repo, &at_head, rel_path, WHAT)? {
        TextAt::Text(text) => text,
        TextAt::Absent | TextAt::NotADocument(_) => match text_at(repo, cutoff, rel_path, WHAT)? {
            TextAt::Text(text) => text,
            TextAt::Absent | TextAt::NotADocument(_) => return Ok(None),
        },
    };
    let Ok((Some(fm), _)) = crate::librarian::frontmatter::parse(&text) else {
        return Ok(None);
    };
    if !is_entry_frontmatter(&fm) {
        return Ok(None);
    }
    Ok(parse_entry(&fm)
        .ok()
        .map(|meta| meta.log)
        .filter(|log| !log.is_empty()))
}

/// The rules of the cutoff commit, as the build reads them ([`rules_from_commit`]), with git's own
/// text taken out of a failure.
pub fn rules_at(repo: &git2::Repository, cutoff: &Cutoff) -> anyhow::Result<Vec<CompiledRule>> {
    let read = || -> anyhow::Result<Vec<CompiledRule>> {
        let commit = cutoff_commit(repo, cutoff)?;
        rules_from_commit(repo, &commit)
    };
    read().map_err(|e| no_git_message("read the rules of the cutoff commit", e))
}

/// The repository of the checkout at `root`, or a refusal with git2's class and code only.
pub fn open_checkout(root: &std::path::Path) -> anyhow::Result<git2::Repository> {
    git2::Repository::open(root).map_err(|e| git_refusal("open this checkout's repository", &e))
}

/// How many first-parent steps the cutoff commit is from `HEAD` (0 is `HEAD`): its `walk_pos` in
/// the history the derived index walks from `HEAD` (`history::walk`). `None` when the commit is
/// not on that line (a commit of a merged side branch), the walk having reached the root or the
/// shallow boundary.
pub fn cutoff_position(repo: &git2::Repository, cutoff: &Cutoff) -> anyhow::Result<Option<i64>> {
    let head = head_commit(repo)?;
    Ok(first_parent_find(head, |commit, pos| {
        (commit.id() == cutoff.commit).then_some(pos)
    })?
    .ok())
}

/// `err` with git's own text taken out: when a git2 error is anywhere in its chain, a recoverable
/// refusal that carries that error's class and code alone. libgit2's messages name files (a pack
/// or an object it cannot open), and so an absolute path. Any other error is returned as it is:
/// the refusals of the key space file (a link, a parse error) name the commit and the relative
/// path only.
fn no_git_message(what: &str, err: anyhow::Error) -> anyhow::Error {
    match err.chain().find_map(|e| e.downcast_ref::<git2::Error>()) {
        Some(git) => git_refusal(what, git),
        None => err,
    }
}

/// Why a path holds no document ([`AtCommit::NotADocument`]): a symlink, a directory or a submodule.
pub(crate) const NOT_A_REGULAR_FILE: &str = "not a regular file";
/// Why a path holds no document: its bytes are not UTF-8.
pub(crate) const NOT_UTF8: &str = "not UTF-8";
/// Why a path holds no document: the commit's key space excludes it.
pub(crate) const OUTSIDE_KEY_SPACE: &str = "outside the key space";

/// Every document of the cutoff commit's tree whose path starts with `under` (a plain string
/// prefix of the repo-relative path: a directory is written with its trailing `/`; `None` is
/// all), sorted by path, each parsed with `rules`. The files are [`scan_commit`]'s, with the
/// cutoff commit's key space: a file with no text (not UTF-8, a symlink, outside the key space)
/// is not a document and is left out. A git failure is a refusal as for [`document_at`].
pub fn documents_at(
    repo: &git2::Repository,
    cutoff: &Cutoff,
    rules: &[CompiledRule],
    under: Option<&str>,
) -> anyhow::Result<Vec<(String, ParsedDocument)>> {
    let read = || -> anyhow::Result<Vec<(String, ParsedDocument)>> {
        let commit = cutoff_commit(repo, cutoff)?;
        let space = key_space_from_commit(repo, &commit)?;
        Ok(scan_commit(repo, &commit, &space)?
            .into_iter()
            .filter(|file| under.is_none_or(|prefix| file.rel_path.starts_with(prefix)))
            .filter_map(|file| {
                let doc = parse_document(&file.rel_path, file.text.as_ref().ok()?, rules);
                Some((file.rel_path, doc))
            })
            .collect())
    };
    read().map_err(|e| no_git_message("read the documents", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::derived::build::{build_full, rules_from_commit, BuildInput};
    use crate::librarian::derived::query;
    use crate::librarian::derived::scan::{open_commit, scan_commit, Skip};
    use crate::librarian::derived::testkit::{
        commit_files, commit_files_at, committed_checkout, git, linked_worktree, repo_with,
        repo_with_raw_tree, FILE, LINK,
    };
    use crate::librarian::identity::key::key_of;
    use crate::librarian::identity::key_space::KeySpace;
    use crate::librarian::tools::LibrarianRecoverableError;

    /// The author time of `testkit::fixed_sig`: the first commit of a fixture.
    const T0: i64 = 1_700_000_000;
    thread_local! {
        /// How many times `cutoff_by_prefix` listed the object database on this thread.
        pub(super) static PREFIX_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    fn prefix_scans() -> usize {
        PREFIX_SCANS.with(std::cell::Cell::get)
    }

    fn sig_at(seconds: i64) -> git2::Signature<'static> {
        git2::Signature::new("Test", "test@example.invalid", &git2::Time::new(seconds, 0)).unwrap()
    }

    /// Move the branch `HEAD` names to `oid`.
    fn move_head(repo: &git2::Repository, oid: git2::Oid) {
        let branch = repo
            .find_reference("HEAD")
            .unwrap()
            .symbolic_target()
            .unwrap()
            .to_owned();
        repo.reference(&branch, oid, true, "fixture").unwrap();
    }

    fn head_id(repo: &git2::Repository) -> git2::Oid {
        repo.head().unwrap().peel_to_commit().unwrap().id()
    }

    /// The commit `oid` as a cutoff, with no time (the document reads do not use it).
    fn cutoff_of(oid: git2::Oid) -> Cutoff {
        Cutoff {
            commit: oid,
            time_ms: 0,
        }
    }

    fn rules_of(repo: &git2::Repository, oid: git2::Oid) -> Vec<CompiledRule> {
        rules_from_commit(repo, &repo.find_commit(oid).unwrap()).unwrap()
    }

    /// The refusal text of `err`, which must be a recoverable one.
    fn refusal(err: anyhow::Error) -> String {
        assert!(
            err.downcast_ref::<LibrarianRecoverableError>().is_some(),
            "not a recoverable refusal: {err:#}"
        );
        format!("{err:#}")
    }

    /// Three commits on `HEAD`, at `T0`, `T0 + 100` and `T0 + 200` seconds.
    fn straight_history(dir: &std::path::Path) -> (git2::Repository, [git2::Oid; 3]) {
        let repo = repo_with(dir, &[("a.md", FILE, b"# One\n")]);
        let c1 = head_id(&repo);
        let c2 = {
            let first = repo.find_commit(c1).unwrap();
            commit_files_at(
                &repo,
                &[("a.md", b"# Two\n")],
                &[&first],
                "two",
                &sig_at(T0 + 100),
                &sig_at(T0 + 100),
            )
        };
        let c3 = {
            let second = repo.find_commit(c2).unwrap();
            commit_files_at(
                &repo,
                &[("a.md", b"# Three\n")],
                &[&second],
                "three",
                &sig_at(T0 + 200),
                &sig_at(T0 + 200),
            )
        };
        move_head(&repo, c3);
        (repo, [c1, c2, c3])
    }

    fn at_time(repo: &git2::Repository, ms: i64) -> Cutoff {
        resolve_cutoff(repo, CutoffSpec::TimestampMs(ms)).unwrap()
    }

    // mutation: compare the prefix against the whole hash string, or name more or fewer than two
    // candidates, or a full id, or let a path into the text.
    #[test]
    fn a_prefix_matching_two_commits_is_refused_naming_two_short_candidates() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(dir.path(), &[("a.md", FILE, b"# A\n")]);
        let mut seen = std::collections::HashMap::new();
        seen.insert(head_id(&repo).to_string()[..4].to_string(), head_id(&repo));
        // Root commits that share no history with HEAD: the first two with one four-character
        // prefix. The ids depend on the content alone, so the pair is the same on every run.
        let (a, b) = (0..)
            .find_map(|i| {
                let text = format!("# {i}\n");
                let oid = commit_files(&repo, &[("a.md", text.as_bytes())], &[], &format!("m{i}"));
                seen.insert(oid.to_string()[..4].to_string(), oid)
                    .map(|earlier| (earlier, oid))
            })
            .unwrap();
        let prefix = a.to_string()[..4].to_string();
        let msg = refusal(resolve_cutoff(&repo, CutoffSpec::Commit(&prefix)).unwrap_err());
        for id in [a, b] {
            assert!(msg.contains(&id.to_string()[..7]), "{msg}");
            assert!(!msg.contains(&id.to_string()[..8]), "short ids only: {msg}");
        }
        assert!(!msg.contains(dir.path().to_str().unwrap()), "{msg}");
    }
    // mutation: list the object database for every prefix (the lookup of one object skipped), or
    // count an object that is no commit; or never list it (the ambiguity test above).
    #[test]
    fn a_prefix_that_starts_one_object_resolves_without_listing_the_objects() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, [c1, c2, c3]) = straight_history(dir.path());
        let before = prefix_scans();
        for (oid, len) in [(c1, 12), (c2, 40), (c3, 9)] {
            let cutoff =
                resolve_cutoff(&repo, CutoffSpec::Commit(&oid.to_string()[..len])).unwrap();
            assert_eq!(cutoff.commit, oid);
        }
        assert_eq!(prefix_scans(), before, "a unique prefix lists no object");

        // A prefix that starts one blob and no commit: no commit starts with it.
        let blob = repo.blob(b"# a blob no commit holds\n").unwrap();
        let prefix = &blob.to_string()[..12];
        let msg = refusal(resolve_cutoff(&repo, CutoffSpec::Commit(prefix)).unwrap_err());
        assert!(
            msg.contains(&format!("no commit starts with {prefix}")),
            "{msg}"
        );
        assert_eq!(prefix_scans(), before);
    }

    // mutation: accept fewer than four characters, a ref name, a tag, `HEAD~2`, or a non-hex
    // string; refuse a hash prefix that names HEAD itself.
    #[test]
    fn a_prefix_under_four_characters_and_a_ref_name_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, [c1, _, c3]) = straight_history(dir.path());
        repo.tag_lightweight("v1", &repo.find_object(c1, None).unwrap(), false)
            .unwrap();
        let too_long = format!("{c3}0");
        for spec in [
            &c3.to_string()[..3],
            &c3.to_string()[..1],
            "",
            "main",
            "master",
            "HEAD",
            "HEAD~2",
            "v1",
            "refs/heads/master",
            "zzzzzz",
            too_long.as_str(),
        ] {
            let msg = refusal(resolve_cutoff(&repo, CutoffSpec::Commit(spec)).unwrap_err());
            assert!(msg.contains("4 hexadecimal"), "{spec:?}: {msg}");
            assert!(msg.contains("timestamp"), "{spec:?}: {msg}");
        }
        // The same hash, long enough, resolves; HEAD is reachable from itself.
        let head = resolve_cutoff(&repo, CutoffSpec::Commit(&c3.to_string()[..4])).unwrap();
        assert_eq!(head.commit, c3);
        let full = resolve_cutoff(&repo, CutoffSpec::Commit(&c3.to_string())).unwrap();
        assert_eq!(full.commit, c3);
        let upper = c1.to_string()[..10].to_uppercase();
        let first = resolve_cutoff(&repo, CutoffSpec::Commit(&upper)).unwrap();
        assert_eq!((first.commit, first.time_ms), (c1, T0 * 1000));
    }

    // mutation: skip the reachability check, or check it against the first-parent chain only, or
    // leave `timestamp` out of the text.
    #[test]
    fn a_commit_not_reachable_from_head_is_refused_and_names_timestamp() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, [c1, ..]) = straight_history(dir.path());
        let first = repo.find_commit(c1).unwrap();
        // A side commit reachable from a merge's second parent only, and a root commit that
        // reaches nothing.
        let side = commit_files(&repo, &[("s.md", b"# S\n")], &[&first], "side");
        let side_commit = repo.find_commit(side).unwrap();
        let head = repo.find_commit(head_id(&repo)).unwrap();
        let merge = commit_files(
            &repo,
            &[("a.md", b"# M\n")],
            &[&head, &side_commit],
            "merge",
        );
        let lost = commit_files(&repo, &[("l.md", b"# L\n")], &[], "lost");
        move_head(&repo, merge);

        let by_side = resolve_cutoff(&repo, CutoffSpec::Commit(&side.to_string()[..12])).unwrap();
        assert_eq!(by_side.commit, side, "a second parent's side is reachable");

        let msg = refusal(
            resolve_cutoff(&repo, CutoffSpec::Commit(&lost.to_string()[..12])).unwrap_err(),
        );
        assert!(msg.contains("not reachable from HEAD"), "{msg}");
        assert!(msg.contains("timestamp"), "{msg}");
        assert!(!msg.contains(dir.path().to_str().unwrap()), "{msg}");

        let msg = refusal(resolve_cutoff(&repo, CutoffSpec::Commit("ffffffffffff")).unwrap_err());
        assert!(msg.contains("no commit"), "{msg}");
        assert!(msg.contains("timestamp"), "{msg}");
    }

    // mutation: walk every parent instead of the first, compare the author time, use `<` for
    // `<=`, or return the oldest instead of the newest qualifying commit.
    #[test]
    fn a_timestamp_picks_the_newest_first_parent_commit_at_or_before_it() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, [c1, c2, c3]) = straight_history(dir.path());
        let pick = |ms: i64| at_time(&repo, ms);
        assert_eq!(pick((T0 + 100) * 1000).commit, c2, "equal is at or before");
        assert_eq!(pick((T0 + 100) * 1000 - 1).commit, c1);
        assert_eq!(pick((T0 + 150) * 1000).commit, c2);
        assert_eq!(pick(T0 * 1000).commit, c1);
        assert_eq!(
            pick((T0 + 200) * 1000),
            Cutoff {
                commit: c3,
                time_ms: (T0 + 200) * 1000
            }
        );

        // c1 <- c2 (committed at +100, authored at +500) <- m (+300, parents c2 and s);
        // s (+150) is on m's second parent only.
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(dir.path(), &[("a.md", FILE, b"# One\n")]);
        let c1 = head_id(&repo);
        let first = repo.find_commit(c1).unwrap();
        let c2 = commit_files_at(
            &repo,
            &[("a.md", b"# Two\n")],
            &[&first],
            "two",
            &sig_at(T0 + 500),
            &sig_at(T0 + 100),
        );
        let s = commit_files_at(
            &repo,
            &[("s.md", b"# S\n")],
            &[&first],
            "side",
            &sig_at(T0 + 150),
            &sig_at(T0 + 150),
        );
        let (c2c, sc) = (repo.find_commit(c2).unwrap(), repo.find_commit(s).unwrap());
        let m = commit_files_at(
            &repo,
            &[("a.md", b"# M\n")],
            &[&c2c, &sc],
            "merge",
            &sig_at(T0 + 300),
            &sig_at(T0 + 300),
        );
        move_head(&repo, m);
        let found = at_time(&repo, (T0 + 200) * 1000);
        assert_eq!(
            found.commit, c2,
            "the side commit is not on the first-parent chain"
        );
        assert_eq!(
            found.time_ms,
            (T0 + 100) * 1000,
            "the committer time, not the author's"
        );
        assert_eq!(at_time(&repo, (T0 + 300) * 1000).commit, m);
        assert_eq!(at_time(&repo, (T0 + 99) * 1000).commit, c1);
    }

    // mutation: refuse a time after HEAD, or answer with the oldest commit.
    #[test]
    fn a_timestamp_in_the_future_is_head() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, [.., c3]) = straight_history(dir.path());
        for ms in [(T0 + 201) * 1000, i64::MAX] {
            let found = at_time(&repo, ms);
            assert_eq!((found.commit, found.time_ms), (c3, (T0 + 200) * 1000));
        }
    }

    // mutation: answer with the oldest commit, or leave its time out of the text.
    #[test]
    fn a_timestamp_before_the_first_commit_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, _) = straight_history(dir.path());
        for ms in [T0 * 1000 - 1, 0, i64::MIN] {
            let msg = refusal(resolve_cutoff(&repo, CutoffSpec::TimestampMs(ms)).unwrap_err());
            assert!(msg.contains(&(T0 * 1000).to_string()), "{msg}");
            assert!(!msg.contains(dir.path().to_str().unwrap()), "{msg}");
        }
        // An unborn HEAD is a refusal too, for both specs.
        let empty = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(empty.path()).unwrap();
        refusal(resolve_cutoff(&repo, CutoffSpec::TimestampMs(0)).unwrap_err());
        refusal(resolve_cutoff(&repo, CutoffSpec::Commit("abcdef")).unwrap_err());
    }

    // mutation: read the working tree, or HEAD's blob, instead of the cutoff commit's.
    #[test]
    fn document_at_reads_the_blob_of_that_commit_not_the_working_tree() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("checkout");
        committed_checkout(&root, &[("docs/a.md", "# First\n")]);
        let first = git(&root, &["rev-parse", "HEAD"]).trim().to_string();
        std::fs::write(root.join("docs/a.md"), "# Second\n").unwrap();
        git(
            &root,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "--quiet",
                "-am",
                "second",
            ],
        );
        std::fs::write(root.join("docs/a.md"), "# Third, not committed\n").unwrap();
        let repo = git2::Repository::open(&root).unwrap();
        let title_at = |cutoff: &Cutoff| match document_at(
            &repo,
            cutoff,
            "docs/a.md",
            &rules_of(&repo, cutoff.commit),
        )
        .unwrap()
        {
            AtCommit::Document(d) => d.metadata.title,
            other => panic!("not a document: {other:?}"),
        };
        let past = resolve_cutoff(&repo, CutoffSpec::Commit(&first[..12])).unwrap();
        assert_eq!(past.commit.to_string(), first);
        assert_eq!(title_at(&past).as_deref(), Some("First"));
        let head = at_time(&repo, i64::MAX);
        assert_eq!(title_at(&head).as_deref(), Some("Second"));
    }

    // mutation: list a link, a submodule or a directory as a document, or as absent; give them
    // another reason.
    #[test]
    fn document_at_reports_a_symlink_a_submodule_and_a_directory_as_not_a_regular_file() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with_raw_tree(dir.path(), |repo, root| {
            let blob = repo.blob(b"# Text\n").unwrap();
            let link = repo.blob(b"ok.md").unwrap();
            let mut sub = repo.treebuilder(None).unwrap();
            sub.insert("x.md", blob, FILE as i32).unwrap();
            let sub_id = sub.write().unwrap();
            root.insert("ok.md", blob, FILE as i32).unwrap();
            root.insert("link.md", link, LINK as i32).unwrap();
            root.insert("dir.md", sub_id, 0o040000).unwrap();
            // A submodule is a commit entry whose object is not in this repository.
            let gitlink = git2::Oid::from_bytes(&[7; 20]).unwrap();
            root.insert("sub.md", gitlink, 0o160000).unwrap();
        });
        let head = head_id(&repo);
        let rules = rules_of(&repo, head);
        let at = |p: &str| document_at(&repo, &cutoff_of(head), p, &rules).unwrap();
        assert!(matches!(at("ok.md"), AtCommit::Document(_)));
        for p in ["link.md", "dir.md", "sub.md"] {
            assert_eq!(at(p), AtCommit::NotADocument("not a regular file"), "{p}");
        }
    }

    // mutation: decode with replacement characters, or call the file absent.
    #[test]
    fn document_at_reports_non_utf8_as_not_utf8() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(dir.path(), &[("bad.md", FILE, &[0x66, 0xff, 0xfe, 0x6f])]);
        let head = head_id(&repo);
        let got = document_at(&repo, &cutoff_of(head), "bad.md", &rules_of(&repo, head)).unwrap();
        assert_eq!(got, AtCommit::NotADocument("not UTF-8"));
    }
    /// A fixture repository that lost one object, reopened so no handle holds it in a cache, with
    /// its `HEAD` commit and its rules (read before the object went: they are not what is tested).
    fn repo_missing(
        dir: &std::path::Path,
        entries: &[(&str, u32, &[u8])],
        victim: impl Fn(&git2::Commit) -> git2::Oid,
    ) -> (git2::Repository, git2::Oid, Vec<CompiledRule>) {
        let repo = repo_with(dir, entries);
        let head = head_id(&repo);
        let rules = rules_of(&repo, head);
        let oid = victim(&repo.find_commit(head).unwrap());
        crate::librarian::derived::testkit::delete_loose_object(&repo, oid);
        drop(repo);
        (git2::Repository::open(dir).unwrap(), head, rules)
    }

    /// The text of a refusal that must come from the `git_refusal` boundary: a recoverable one with
    /// git2's class and code, none of git's own message, and no path of the repository.
    fn assert_boundary_refusal(err: anyhow::Error, dir: &std::path::Path, what: &str) {
        let msg = refusal(err);
        assert!(msg.contains("git2 error class"), "{what}: {msg}");
        assert!(!msg.contains("not found"), "{what}: git's message: {msg}");
        let path = dir.to_str().unwrap();
        assert!(
            !msg.contains(path),
            "{what}: names the repository path: {msg}"
        );
    }

    // mutation: return the error of `entry_at`, `scan_commit` or `key_space_from_commit` as it
    // comes (a plain anyhow error with git2's message in its chain, not a recoverable refusal).
    #[test]
    fn a_missing_object_is_a_refusal_with_git2s_class_and_code_and_no_message() {
        let entries: &[(&str, u32, &[u8])] = &[
            (
                ".codescout/key-space.toml",
                FILE,
                b"exclude = [\"contrib\"]\n",
            ),
            ("docs/a.md", FILE, b"# A\n"),
        ];
        let id_at = |c: &git2::Commit, p: &str| {
            c.tree()
                .unwrap()
                .get_path(std::path::Path::new(p))
                .unwrap()
                .id()
        };
        type Victim<'a> = Box<dyn Fn(&git2::Commit) -> git2::Oid + 'a>;
        let victims: Vec<(&str, Victim)> = vec![
            (
                "the blob of the document",
                Box::new(|c| id_at(c, "docs/a.md")),
            ),
            ("the tree of its directory", Box::new(|c| id_at(c, "docs"))),
            (
                "the key-space blob",
                Box::new(|c| id_at(c, ".codescout/key-space.toml")),
            ),
            ("the root tree", Box::new(|c| c.tree_id())),
        ];
        for (what, victim) in victims {
            let dir = tempfile::tempdir().unwrap();
            let (repo, head, rules) = repo_missing(dir.path(), entries, victim);
            let cutoff = cutoff_of(head);
            let one = document_at(&repo, &cutoff, "docs/a.md", &rules).unwrap_err();
            assert_boundary_refusal(one, dir.path(), &format!("document_at, {what}"));
            let all = documents_at(&repo, &cutoff, &rules, None).unwrap_err();
            assert_boundary_refusal(all, dir.path(), &format!("documents_at, {what}"));
        }
    }

    // mutation: as above, for the one failure whose git2 message does name an absolute path (an
    // object file the process may not open).
    #[cfg(unix)]
    #[test]
    fn an_unreadable_object_names_no_path_in_the_refusal() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(dir.path(), &[("docs/a.md", FILE, b"# A\n")]);
        let head = head_id(&repo);
        let rules = rules_of(&repo, head);
        let blob = repo
            .find_commit(head)
            .unwrap()
            .tree()
            .unwrap()
            .get_path(std::path::Path::new("docs/a.md"))
            .unwrap()
            .id();
        let hex = blob.to_string();
        let file = repo.path().join("objects").join(&hex[..2]).join(&hex[2..]);
        drop(repo);
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&file).is_ok() {
            // Running as a user that ignores file modes (root): the failure cannot be made.
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
            return;
        }
        let repo = git2::Repository::open(dir.path()).unwrap();
        let raw = repo.find_blob(blob).unwrap_err();
        let path = dir.path().to_str().unwrap();
        assert!(
            raw.message().contains(path),
            "premise: git2's own message names the object file: {}",
            raw.message()
        );
        let cutoff = cutoff_of(head);
        let one = document_at(&repo, &cutoff, "docs/a.md", &rules).unwrap_err();
        assert_boundary_refusal(one, dir.path(), "document_at");
        let all = documents_at(&repo, &cutoff, &rules, None).unwrap_err();
        assert_boundary_refusal(all, dir.path(), "documents_at");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    }

    // mutation: ignore the cutoff commit's key space, or read it from HEAD, or decode before
    // checking it (an excluded non-UTF-8 file is outside the key space, as `scan_commit` says).
    #[test]
    fn document_at_reports_a_file_outside_the_key_space() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(
            dir.path(),
            &[
                (
                    ".codescout/key-space.toml",
                    FILE,
                    b"exclude = [\"contrib\"]\n",
                ),
                ("contrib/a.md", FILE, b"# Outside\n"),
                ("contrib/bad.md", FILE, &[0xff, 0xfe]),
                ("docs/a.md", FILE, b"# Inside\n"),
            ],
        );
        let first = head_id(&repo);
        // A later commit drops the exclusion: the cutoff commit's key space decides.
        let later = {
            let parent = repo.find_commit(first).unwrap();
            commit_files(
                &repo,
                &[
                    ("contrib/a.md", b"# Outside\n"),
                    ("docs/a.md", b"# Inside\n"),
                ],
                &[&parent],
                "drop the key space",
            )
        };
        move_head(&repo, later);
        let rules = rules_of(&repo, first);
        let at = |c: git2::Oid, p: &str| document_at(&repo, &cutoff_of(c), p, &rules).unwrap();
        for p in ["contrib/a.md", "contrib/bad.md"] {
            assert_eq!(
                at(first, p),
                AtCommit::NotADocument("outside the key space")
            );
        }
        assert!(matches!(at(first, "docs/a.md"), AtCommit::Document(_)));
        assert!(matches!(at(later, "contrib/a.md"), AtCommit::Document(_)));
    }

    // mutation: any path that is not a listed `.md` blob answers other than `Absent`; a path with
    // an empty component, an uppercase extension or a file in the middle is found.
    #[test]
    fn a_path_absent_at_the_commit_is_absent() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(
            dir.path(),
            &[
                ("docs/a.md", FILE, b"# A\n"),
                ("UP.MD", FILE, b"# Up\n"),
                ("notes.txt", FILE, b"text"),
            ],
        );
        let head = head_id(&repo);
        let rules = rules_of(&repo, head);
        for p in [
            "",
            "nothing.md",
            "docs/nothing.md",
            "docs/a.md/x.md",
            "docs//a.md",
            "./docs/a.md",
            "UP.MD",
            "notes.txt",
            "docs",
        ] {
            let got = document_at(&repo, &cutoff_of(head), p, &rules).unwrap();
            assert_eq!(got, AtCommit::Absent, "{p:?}");
        }
    }

    // mutation: classify a listed file other than as `scan_commit` does; list a file `scan_commit`
    // does not.
    #[test]
    fn document_at_agrees_with_scan_commit_on_every_path() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(
            dir.path(),
            &[
                (
                    ".codescout/key-space.toml",
                    FILE,
                    b"exclude = [\"contrib\"]\n",
                ),
                ("a.md", FILE, b"# A\n"),
                ("bad.md", FILE, &[0xff]),
                ("link.md", LINK, b"a.md"),
                ("contrib/c.md", FILE, b"# C\n"),
                ("docs/d.md", FILE, b"# D\n"),
                ("UP.MD", FILE, b"# Up\n"),
                ("src/lib.rs", FILE, b"fn main() {}"),
            ],
        );
        let commit = open_commit(&repo, "HEAD").unwrap();
        let space = KeySpace::from_patterns(&["contrib"]).unwrap();
        let listed = scan_commit(&repo, &commit, &space).unwrap();
        assert_eq!(listed.len(), 5, "precondition: the listed files");
        let rules = rules_of(&repo, commit.id());
        let cutoff = cutoff_of(commit.id());
        for file in &listed {
            let got = document_at(&repo, &cutoff, &file.rel_path, &rules).unwrap();
            match &file.text {
                Ok(_) => assert!(matches!(got, AtCommit::Document(_)), "{}", file.rel_path),
                Err(Skip::NotUtf8) => assert_eq!(got, AtCommit::NotADocument("not UTF-8")),
                Err(Skip::Symlink) => {
                    assert_eq!(got, AtCommit::NotADocument("not a regular file"))
                }
                Err(Skip::OutsideKeySpace) => {
                    assert_eq!(got, AtCommit::NotADocument("outside the key space"))
                }
                Err(Skip::ReadRefused) => panic!("a commit scan never reads the working tree"),
            }
        }
        // What the scan does not list is absent.
        for p in ["UP.MD", "src/lib.rs", "nothing.md"] {
            let got = document_at(&repo, &cutoff, p, &rules).unwrap();
            assert_eq!(got, AtCommit::Absent, "{p}");
        }
    }

    /// The documents the E2 build indexes at `HEAD` and `documents_at` reads at it must be one
    /// set: the same `rel_path`s and, per path, the same `kind`, `status`, `title` and key.
    // mutation: select the files differently from `scan_commit` (include a skipped file, drop a
    // nested one, list an uppercase `.MD`), parse with other rules, or sort differently.
    #[test]
    fn documents_at_head_equals_the_documents_of_the_index() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(
            dir.path(),
            &[
                (
                    ".codescout/key-space.toml",
                    FILE,
                    b"exclude = [\"contrib\"]\n",
                ),
                ("README.md", FILE, b"# Readme\n\nText.\n"),
                (
                    "docs/a.md",
                    FILE,
                    b"---\nstatus: superseded\ntitle: Alpha\n---\n\n# Heading\n",
                ),
                ("docs/B c.md", FILE, b"# B with a space\n"),
                ("docs/deep/er/d.md", FILE, b"# Deep\n\n## One\n\n## Two\n"),
                ("plans/p.md", FILE, b"---\nstatus: active\n---\n# Plan\n"),
                ("notes/bad.md", FILE, &[0xff, 0xfe]),
                ("notes/link.md", LINK, b"../README.md"),
                ("contrib/x.md", FILE, b"# Outside\n"),
                ("UP.MD", FILE, b"# Upper\n"),
                ("src/lib.rs", FILE, b"fn main() {}"),
            ],
        );
        let commit = open_commit(&repo, "HEAD").unwrap();
        let input =
            BuildInput::from_commit(&repo, &commit, std::path::Path::new("/fixture")).unwrap();
        let mut conn = crate::librarian::derived::schema::open_in_memory().unwrap();
        build_full(&mut conn, &input).unwrap();
        let indexed: Vec<_> = query::documents(&conn)
            .unwrap()
            .into_iter()
            .map(|d| (d.rel_path, d.kind, d.status, d.title, d.key))
            .collect();

        let cutoff = cutoff_of(commit.id());
        let read: Vec<_> = documents_at(&repo, &cutoff, &rules_of(&repo, commit.id()), None)
            .unwrap()
            .into_iter()
            .map(|(rel_path, doc)| {
                let key = key_of(&rel_path).ok().map(|k| k.as_str().to_owned());
                let m = doc.metadata;
                (rel_path, m.kind, m.status, m.title, key)
            })
            .collect();
        assert!(indexed.len() >= 5, "precondition: {indexed:?}");
        assert_eq!(read, indexed);
        let paths: Vec<&str> = read.iter().map(|r| r.0.as_str()).collect();
        for skipped in ["notes/bad.md", "notes/link.md", "contrib/x.md", "UP.MD"] {
            assert!(!paths.contains(&skipped), "{skipped} is not a document");
        }
    }

    // mutation: a prefix that matches nothing lists everything, or a directory prefix is read as
    // a component match.
    #[test]
    fn documents_at_filters_by_a_path_prefix_and_sorts_by_path() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(
            dir.path(),
            &[
                ("z.md", FILE, b"# Z\n"),
                ("docs/b.md", FILE, b"# B\n"),
                ("docs/a.md", FILE, b"# A\n"),
                ("docs2/c.md", FILE, b"# C\n"),
            ],
        );
        let head = head_id(&repo);
        let rules = rules_of(&repo, head);
        let paths = |under: Option<&str>| -> Vec<String> {
            documents_at(&repo, &cutoff_of(head), &rules, under)
                .unwrap()
                .into_iter()
                .map(|(p, _)| p)
                .collect()
        };
        assert_eq!(
            paths(None),
            ["docs/a.md", "docs/b.md", "docs2/c.md", "z.md"]
        );
        assert_eq!(paths(Some("docs/")), ["docs/a.md", "docs/b.md"]);
        assert_eq!(paths(Some("docs/a")), ["docs/a.md"]);
        assert!(paths(Some("nothing/")).is_empty());
        assert!(paths(Some("a.md")).is_empty(), "a prefix, not a substring");
    }

    // mutation: read the working tree of the checkout the repository was opened at, or need a
    // work dir.
    #[test]
    fn documents_at_works_in_a_linked_worktree_and_a_bare_repository() {
        let (tmp, main, wt, _project) =
            linked_worktree(&[("docs/a.md", "# A\n"), ("docs/b.md", "# B\n")]);
        let expected = ["docs/a.md", "docs/b.md"];
        let read = |repo: &git2::Repository| -> Vec<String> {
            let cutoff = at_time(repo, i64::MAX);
            let head = cutoff.commit;
            assert_eq!(head, head_id(repo));
            let docs = documents_at(repo, &cutoff, &rules_of(repo, head), None).unwrap();
            let one = document_at(repo, &cutoff, "docs/a.md", &rules_of(repo, head)).unwrap();
            assert!(matches!(one, AtCommit::Document(_)));
            docs.into_iter().map(|(p, _)| p).collect()
        };

        let linked = git2::Repository::open(&wt).unwrap();
        assert!(linked.is_worktree(), "precondition: a linked worktree");
        // No working-tree file is read: delete them all.
        std::fs::remove_dir_all(wt.join("docs")).unwrap();
        assert_eq!(read(&linked), expected);

        let bare_path = tmp.path().join("bare.git");
        git(
            tmp.path(),
            &[
                "clone",
                "--quiet",
                "--bare",
                &format!("file://{}", main.display()),
                bare_path.to_str().unwrap(),
            ],
        );
        let bare = git2::Repository::open(&bare_path).unwrap();
        assert!(bare.is_bare(), "precondition: a bare repository");
        assert_eq!(read(&bare), expected);
    }
    /// An entry document with a two-item log, as `parse_entry` reads it.
    const ENTRY_WITH_LOG: &str = "---\nentry_kind: finding\ntitle: E\nstatus: fixed\n\
        status_since: 2026-11-02\ncreated: 2026-11-01\nlog:\n- 2026-11-01 open created alice\n\
        - 2026-11-02 open -> fixed bob\n---\n# E\n";

    // mutation: read the log of a document that is no entry document, give an empty log as
    // `Some`, read the target of a symlink, refuse an absent path, or lose or reorder an item.
    #[test]
    fn entry_log_at_reads_the_log_of_an_entry_document_and_of_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let no_log = "---\nentry_kind: finding\ntitle: E\nstatus: open\nstatus_since: 2026-11-01\n\
                      created: 2026-11-01\n---\n# E\n";
        let unparsed = "---\nentry_kind: finding\ntitle: E\nstatus: open\nlog:\n\
                        - 2026-11-01 open created alice\n---\n# E\n";
        let not_an_entry =
            "---\ntitle: P\nstatus: active\nlog:\n- 2026-11-01 open created alice\n---\n# P\n";
        let repo = repo_with(
            dir.path(),
            &[
                ("docs/e.md", FILE, ENTRY_WITH_LOG.as_bytes()),
                ("docs/no-log.md", FILE, no_log.as_bytes()),
                ("docs/unparsed.md", FILE, unparsed.as_bytes()),
                ("docs/plain.md", FILE, not_an_entry.as_bytes()),
                ("docs/link.md", LINK, b"e.md"),
                ("docs/e.txt", FILE, ENTRY_WITH_LOG.as_bytes()),
            ],
        );
        let cutoff = cutoff_of(head_id(&repo));

        let log = entry_log_at(&repo, &cutoff, "docs/e.md")
            .unwrap()
            .expect("the entry's log");
        let lines: Vec<String> = log.iter().map(|i| i.render().unwrap()).collect();
        assert_eq!(
            lines,
            [
                "2026-11-01 open created alice",
                "2026-11-02 open -> fixed bob"
            ]
        );
        for none in [
            "docs/no-log.md",
            "docs/unparsed.md",
            "docs/plain.md",
            "docs/link.md",
            "docs/e.txt",
            "docs/absent.md",
        ] {
            assert_eq!(
                entry_log_at(&repo, &cutoff, none).unwrap(),
                None,
                "{none} has no entry log"
            );
        }
        // The selection is `document_at`'s: the symlink is no document there either.
        assert_eq!(
            document_at(&repo, &cutoff, "docs/link.md", &[]).unwrap(),
            AtCommit::NotADocument(NOT_A_REGULAR_FILE)
        );
    }
    // mutation: read the log from the cutoff commit's blob when HEAD holds the file (a squash
    // leaves that blob short), or give `None` when HEAD lacks it (deleted, or moved to another
    // path).
    #[test]
    fn entry_log_at_reads_the_current_log_and_the_cutoff_blob_when_head_lacks_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let short = "---\nentry_kind: finding\ntitle: E\nstatus: open\nstatus_since: 2026-11-01\n\
                     created: 2026-11-01\nlog:\n- 2026-11-01 open created alice\n---\n# E\n";
        let repo = repo_with(
            dir.path(),
            &[
                ("docs/e.md", FILE, short.as_bytes()),
                ("docs/gone.md", FILE, short.as_bytes()),
                ("docs/moved.md", FILE, short.as_bytes()),
            ],
        );
        let c1 = head_id(&repo);
        let c2 = commit_files_at(
            &repo,
            &[
                ("docs/e.md", ENTRY_WITH_LOG.as_bytes()),
                ("docs/elsewhere/moved.md", short.as_bytes()),
            ],
            &[&repo.find_commit(c1).unwrap()],
            "squash",
            &sig_at(T0 + 100),
            &sig_at(T0 + 100),
        );
        move_head(&repo, c2);
        let lines = |cutoff: Cutoff, rel: &str| -> Option<Vec<String>> {
            entry_log_at(&repo, &cutoff, rel)
                .unwrap()
                .map(|log| log.iter().map(|i| i.render().unwrap()).collect())
        };
        let one = vec!["2026-11-01 open created alice".to_owned()];

        assert_eq!(
            lines(cutoff_of(c1), "docs/e.md"),
            Some(vec![
                "2026-11-01 open created alice".to_owned(),
                "2026-11-02 open -> fixed bob".to_owned(),
            ]),
            "HEAD's log, not the cutoff blob's single item"
        );
        assert_eq!(lines(cutoff_of(c1), "docs/gone.md"), Some(one.clone()));
        assert_eq!(
            lines(cutoff_of(c1), "docs/moved.md"),
            Some(one),
            "a path HEAD moved away is read as absent there"
        );
        assert_eq!(lines(cutoff_of(c2), "docs/gone.md"), None, "absent at both");
    }

    // mutation: pass git's message on (it names the object database's directory), or read a
    // blob that is gone as no log.
    #[test]
    fn entry_log_at_refuses_a_missing_blob_with_git_class_and_code_only() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(
            dir.path(),
            &[("docs/e.md", FILE, ENTRY_WITH_LOG.as_bytes())],
        );
        let head = head_id(&repo);
        let blob = repo
            .find_commit(head)
            .unwrap()
            .tree()
            .unwrap()
            .get_path(std::path::Path::new("docs/e.md"))
            .unwrap()
            .id();
        crate::librarian::derived::testkit::delete_loose_object(&repo, blob);
        let repo = git2::Repository::open(dir.path()).unwrap();

        let msg = refusal(entry_log_at(&repo, &cutoff_of(head), "docs/e.md").unwrap_err());
        assert!(msg.contains("git cannot read the entry log"), "{msg}");
        assert!(msg.contains("git2 error class"), "{msg}");
        assert!(!msg.contains(dir.path().to_str().unwrap()), "{msg}");
    }

    // mutation: count from the root, start at 1, follow the second parent of a merge, or give a
    // side-branch commit a position; or disagree with the `walk_pos` the history walk stores.
    #[test]
    fn cutoff_position_is_the_first_parent_step_count_the_history_walk_stores() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, [c1, c2, c3]) = straight_history(dir.path());
        let side = commit_files_at(
            &repo,
            &[("a.md", b"# Side\n")],
            &[&repo.find_commit(c2).unwrap()],
            "side",
            &sig_at(T0 + 250),
            &sig_at(T0 + 250),
        );
        let merge = commit_files_at(
            &repo,
            &[("a.md", b"# Merge\n")],
            &[
                &repo.find_commit(c3).unwrap(),
                &repo.find_commit(side).unwrap(),
            ],
            "merge",
            &sig_at(T0 + 300),
            &sig_at(T0 + 300),
        );
        move_head(&repo, merge);
        let position = |oid| cutoff_position(&repo, &cutoff_of(oid)).unwrap();

        assert_eq!(
            [position(merge), position(c3), position(c2), position(c1)],
            [Some(0), Some(1), Some(2), Some(3)]
        );
        assert_eq!(position(side), None, "a side-branch commit is off the line");

        // A time's cutoff carries the position its walk found, the same one.
        for (oid, secs) in [(merge, T0 + 300), (c3, T0 + 299), (c2, T0 + 100), (c1, T0)] {
            let located = resolve_located(&repo, CutoffSpec::TimestampMs(secs * 1000)).unwrap();
            assert_eq!(located.cutoff.commit, oid);
            assert_eq!(located.walked_pos, position(oid), "{oid}");
            assert_eq!(located.position(&repo).unwrap(), position(oid));
        }
        // A hash prefix walks no line: the position is walked for it, None off the line.
        let by_side = resolve_located(&repo, CutoffSpec::Commit(&side.to_string())).unwrap();
        assert_eq!(by_side.walked_pos, None);
        assert_eq!(by_side.position(&repo).unwrap(), None);
        let by_c2 = resolve_located(&repo, CutoffSpec::Commit(&c2.to_string())).unwrap();
        assert_eq!(by_c2.position(&repo).unwrap(), Some(2));

        // The history the index stores for `a.md` gives the same positions.
        let commit = open_commit(&repo, "HEAD").unwrap();
        let input =
            BuildInput::from_commit(&repo, &commit, std::path::Path::new("/fixture")).unwrap();
        let mut conn = crate::librarian::derived::schema::open_in_memory().unwrap();
        build_full(&mut conn, &input).unwrap();
        let stored: Vec<(i64, String)> = query::history_of(&conn, "a.md")
            .unwrap()
            .into_iter()
            .map(|r| (r.walk_pos, r.commit_sha))
            .collect();
        let expected: Vec<(i64, String)> = [merge, c3, c2, c1]
            .iter()
            .map(|oid| (position(*oid).unwrap(), oid.to_string()))
            .collect();
        assert_eq!(stored, expected);
    }
}
