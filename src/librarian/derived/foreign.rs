//! A read of the derived index of another checkout that writes nothing there.
//!
//! The index of the checkout being read is opened `immutable=1`: SQLite reads the main file
//! only, takes no lock and creates no `-shm` or `-wal` file, so nothing is created, locked or
//! refreshed, and the open works in a folder the user cannot write to and leaves every file of
//! that checkout as it was. The price is that rows still in the write-ahead log are not seen: the
//! view is the last checkpointed commit. A checkpoint cut short by a crash can leave a file that an
//! immutable read sees as torn until its owner opens the index again; SQLite may then return wrong
//! rows without an error. So [`judge`] treats a missing or ambiguous answer as uncertain and
//! confirms it by a second read, and a verdict that depends on the index being current says which
//! commit the index holds.
//! [`schema::open`] is never called here, because it creates the file, switches it to WAL and may
//! empty an index of an older schema.
//!
//! [`resolve_repo`] turns a repository name into the checkout that declares it and its index, and
//! [`judge`] turns one citation into a [`Verdict`] against that index.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};

use super::schema::{derived_catalog_in, SCHEMA_VERSION};
use crate::librarian::current_project::{self, linked_checkout, lookup_git_root};
use crate::librarian::identity::checkouts::{
    find_named, scan_roots_for, Bound, NamedReport, ScanLimits,
};
use crate::librarian::identity::key::Key;
use crate::librarian::identity::repo_name::{self, RepoName};
use crate::librarian::workspace::WorkspaceConfig;

/// The derived index of another checkout, opened for reading only.
pub(crate) struct Foreign {
    /// The read-only connection. Its view is the main index file, as of the last checkpoint.
    pub conn: Connection,
    /// The commit the index was built at (`commit_sha` of its `checkout` row).
    pub commit_sha: String,
}

/// Why the index of a checkout is not served: a fixed text that names no path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotServed(pub String);

impl std::fmt::Display for NotServed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

const NO_INDEX: &str = "no derived index";
const NOT_AN_INDEX: &str = "not a derived index";
const OTHER_SCHEMA: &str = "index of another schema";
const UNREADABLE: &str = "index could not be read";

fn not_served(reason: &str) -> NotServed {
    NotServed(reason.to_owned())
}

/// Open the derived index of the checkout at `git_root` for reading, writing nothing.
///
/// Served only when `<git_root>/.codescout/derived.db` is a regular file, a SQLite database whose
/// `user_version` is this build's [`SCHEMA_VERSION`] and which holds a `checkout` row. Every other
/// state is a [`NotServed`] with a fixed text, never a path.
pub(crate) fn open(git_root: &Path) -> Result<Foreign, NotServed> {
    let path = derived_catalog_in(git_root);
    match std::fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return Err(not_served(NOT_AN_INDEX)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(not_served(NO_INDEX)),
        Err(_) => return Err(not_served(UNREADABLE)),
    }
    let conn = open_immutable(&path)?;
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(|e| classify(&e))?;
    if version == 0 {
        return Err(not_served(NOT_AN_INDEX));
    }
    if version != SCHEMA_VERSION {
        return Err(not_served(OTHER_SCHEMA));
    }
    let commit_sha = conn
        .query_row("SELECT commit_sha FROM checkout", [], |r| {
            r.get::<_, String>(0)
        })
        .map_err(|_| not_served(UNREADABLE))?;
    Ok(Foreign { conn, commit_sha })
}

/// The index file at `path` as a read-only, immutable connection.
fn open_immutable(path: &Path) -> Result<Connection, NotServed> {
    let path = std::path::absolute(path).map_err(|_| not_served(UNREADABLE))?;
    let mut url = url::Url::from_file_path(&path).map_err(|()| not_served(UNREADABLE))?;
    url.set_query(Some("immutable=1"));
    Connection::open_with_flags(
        url.as_str(),
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| classify(&e))
}

/// What a key (and a token) names in an index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lookup {
    /// One document holds the key, and, when a token was asked, exactly one document defines it.
    Found,
    /// No document holds the key.
    NoKey,
    /// More than one document holds the key, or the index records a `duplicate_key` for it.
    AmbiguousKey,
    /// One document holds the key and neither it nor a document the key owns defines the token.
    NoToken,
    /// More than one document that the key names or owns defines the token.
    AmbiguousToken,
}

/// Look `key` up in the index of `conn`, and `token` as the home resolver does: the token is
/// defined by the document that holds the key or by a document the key owns (`owner_key`).
///
/// Reads `document`, `problem` and `entry` only.
pub(crate) fn lookup(
    conn: &Connection,
    key: &Key,
    token: Option<&str>,
) -> rusqlite::Result<Lookup> {
    let mut stmt = conn.prepare("SELECT rel_path FROM document WHERE \"key\" = ?1 LIMIT 2")?;
    let holders: Vec<String> = stmt
        .query_map([key.as_str()], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let collision: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM problem WHERE kind = 'duplicate_key' AND \"key\" = ?1)",
        [key.as_str()],
        |r| r.get(0),
    )?;
    if collision || holders.len() > 1 {
        return Ok(Lookup::AmbiguousKey);
    }
    let Some(rel_path) = holders.first() else {
        return Ok(Lookup::NoKey);
    };
    let Some(token) = token else {
        return Ok(Lookup::Found);
    };
    let defined: i64 = conn.query_row(
        "SELECT count(*) FROM (\
           SELECT d.rel_path FROM document d JOIN entry e ON e.rel_path = d.rel_path \
             WHERE e.token = ?2 AND (d.rel_path = ?1 OR d.owner_key = ?3) \
           GROUP BY d.rel_path)",
        rusqlite::params![rel_path, token, key.as_str()],
        |r| r.get(0),
    )?;
    Ok(match defined {
        0 => Lookup::NoToken,
        1 => Lookup::Found,
        _ => Lookup::AmbiguousToken,
    })
}

/// The commit `HEAD` of the checkout at `git_root`, read from its repository; `None` on any error.
pub(crate) fn head_sha(git_root: &Path) -> Option<String> {
    let repo = git2::Repository::open(git_root).ok()?;
    let id = repo.head().ok()?.peel_to_commit().ok()?.id();
    Some(id.to_string())
}

/// The citing checkout: its canonical root and, for a linked worktree, its main checkout. Neither
/// is ever a candidate, and a citing linked worktree scans from its main checkout.
struct Home {
    this: PathBuf,
    main: Option<PathBuf>,
}

impl Home {
    fn of(this_root: &Path) -> Self {
        let this = canonical(this_root);
        let main = linked_checkout(&this).map(|(_, main)| main);
        Home { this, main }
    }

    fn is_own(&self, root: &Path) -> bool {
        root == self.this || self.main.as_deref() == Some(root)
    }
}

/// How a scan looks for the checkouts that declare a name: [`find_named`], or a stand-in.
type Scan<'a> = &'a dyn Fn(&RepoName, &[PathBuf], &ScanLimits) -> NamedReport;

/// The main-checkout roots of the umbrella members of `home` whose `.codescout/repo.toml` declares
/// `name`, in `workspace.toml` order. A linked worktree is replaced by its main checkout and each
/// root appears once; the citing checkout is never returned.
fn umbrella_candidates(home: &Home, ws: &WorkspaceConfig, name: &RepoName) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for member in umbrella_members(&home.this, ws) {
        let Ok(member) = std::fs::canonicalize(member) else {
            continue;
        };
        let Some(git_root) = lookup_git_root(&member) else {
            continue;
        };
        let root = main_checkout(&git_root);
        if matches!(repo_name::read(&root), Ok(Some(declared)) if &declared == name)
            && !home.is_own(&root)
            && !found.contains(&root)
        {
            found.push(root);
        }
    }
    found
}

/// The main-checkout roots that `scan` finds under [`scan_roots_for`] (sorted, each once, the
/// citing checkout never). The flag is true when the scan examined every folder to its depth
/// limit: only a directory limit or a deadline makes it false.
fn scan_candidates(
    home: &Home,
    ws: &WorkspaceConfig,
    name: &RepoName,
    limits: &ScanLimits,
    scan: Scan<'_>,
) -> (Vec<PathBuf>, bool) {
    let scan_from = home.main.as_deref().unwrap_or(&home.this);
    let report = scan(name, &scan_roots_for(scan_from, Some(ws)), limits);
    let mut found: Vec<PathBuf> = Vec::new();
    for root in report.found {
        let root = main_checkout(&canonical(&root));
        if !home.is_own(&root) && !found.contains(&root) {
            found.push(root);
        }
    }
    let exhaustive = !matches!(report.bounded_by, Some(Bound::Dirs | Bound::Deadline));
    (found, exhaustive)
}

/// The umbrella candidates, then the scan candidates that are not among them, and the scan's
/// exhaustive flag. Every candidate is looked at by the caller; [`resolve_with`] is lazy instead.
#[cfg(test)]
fn locate_within(
    this_root: &Path,
    ws: &WorkspaceConfig,
    name: &RepoName,
    limits: &ScanLimits,
) -> (Vec<PathBuf>, bool) {
    let home = Home::of(this_root);
    let mut found = umbrella_candidates(&home, ws, name);
    let (scanned, exhaustive) = scan_candidates(&home, ws, name, limits, &find_named);
    for root in scanned {
        if !found.contains(&root) {
            found.push(root);
        }
    }
    (found, exhaustive)
}

/// The members of the umbrella the checkout at `this_root` belongs to in `ws`; none when it
/// belongs to no umbrella.
fn umbrella_members<'a>(this_root: &Path, ws: &'a WorkspaceConfig) -> &'a [PathBuf] {
    let umbrella = current_project::resolve(this_root, ws).and_then(|cp| cp.umbrella);
    umbrella
        .and_then(|u| ws.umbrellas.iter().find(|w| w.name == u))
        .map_or(&[], |u| u.members.as_slice())
}

/// `git_root` itself, or the main checkout when it is a linked worktree.
fn main_checkout(git_root: &Path) -> PathBuf {
    linked_checkout(git_root).map_or_else(|| git_root.to_path_buf(), |(_, main)| main)
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Where a repository name leads: the derived index of a checkout that declares it, the reason
/// no such index is served, or no checkout that declares it.
pub(crate) enum Resolved {
    /// The first checkout that declares the name and whose index [`open`] serves. `index` is the
    /// one connection to that repository for the whole check.
    Served { root: PathBuf, index: Foreign },
    /// A checkout declares the name and its index is not served, or a directory limit or the
    /// deadline stopped the scan before it found one. A fixed text that names no path.
    NotServed(String),
    /// No checkout declares the name, and the scan examined every folder to its depth limit.
    NoRepo,
}

const SCAN_BOUNDED: &str = "the scan for the repository stopped at its limit and did not find it";

/// Resolve `name` from the checkout at `this_root`: the first umbrella member that declares the
/// name and whose index [`open`] serves. The scan of the folders around the repository runs only
/// when no umbrella member is served; its checkouts come after the members. With no candidate
/// served: `NotServed` with the reason of the first candidate; else `NoRepo` when the scan
/// examined every folder to its depth limit, `NotServed` when a directory limit or the deadline
/// stopped it.
pub(crate) fn resolve_repo(this_root: &Path, ws: &WorkspaceConfig, name: &RepoName) -> Resolved {
    resolve_within(this_root, ws, name, &ScanLimits::default())
}

/// [`resolve_repo`] under `limits`.
fn resolve_within(
    this_root: &Path,
    ws: &WorkspaceConfig,
    name: &RepoName,
    limits: &ScanLimits,
) -> Resolved {
    resolve_with(this_root, ws, name, limits, &find_named)
}

/// [`resolve_within`] with the scan done by `scan`.
fn resolve_with(
    this_root: &Path,
    ws: &WorkspaceConfig,
    name: &RepoName,
    limits: &ScanLimits,
    scan: Scan<'_>,
) -> Resolved {
    let home = Home::of(this_root);
    let umbrella = umbrella_candidates(&home, ws, name);
    let mut first_reason: Option<NotServed> = None;
    for root in &umbrella {
        match open(root) {
            Ok(index) => {
                return Resolved::Served {
                    root: root.clone(),
                    index,
                }
            }
            Err(reason) => {
                first_reason.get_or_insert(reason);
            }
        }
    }
    let (scanned, exhaustive) = scan_candidates(&home, ws, name, limits, scan);
    for root in scanned.into_iter().filter(|r| !umbrella.contains(r)) {
        match open(&root) {
            Ok(index) => return Resolved::Served { root, index },
            Err(reason) => {
                first_reason.get_or_insert(reason);
            }
        }
    }
    match first_reason {
        Some(reason) => Resolved::NotServed(reason.0),
        None if exhaustive => Resolved::NoRepo,
        None => Resolved::NotServed(SCAN_BOUNDED.to_owned()),
    }
}

/// What one citation of another repository comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// The key (and the token, when one is cited) names exactly one thing.
    Ok,
    /// No checkout declares the repository name.
    NoRepo,
    /// The index of the repository is not served, or it changed while it was read.
    NotServed(String),
    /// No document holds the key in the index built at commit `at`. `head` is the checkout's
    /// `HEAD` (`None` when it cannot be read); `current` when `head` is `at`.
    NoKey {
        at: String,
        head: Option<String>,
        current: bool,
    },
    /// The document of the key defines no such token in the index built at commit `at`. `head`
    /// and `current` as for `NoKey`.
    NoToken {
        at: String,
        head: Option<String>,
        current: bool,
    },
    /// More than one document holds the key, in the index built at commit `at`. `head` and
    /// `current` as for `NoKey`.
    AmbiguousKey {
        at: String,
        head: Option<String>,
        current: bool,
    },
    /// More than one document that the key names or owns defines the token, in the index built at
    /// commit `at`. `head` and `current` as for `NoKey`.
    AmbiguousToken {
        at: String,
        head: Option<String>,
        current: bool,
    },
}

const CHANGED: &str = "index changed while it was read";

/// Judge one citation of `key` (and `token`) against `resolved`. A missing or ambiguous answer is
/// confirmed by a second read of the index before it is returned.
pub(crate) fn judge(resolved: &Resolved, key: &Key, token: Option<&str>) -> Verdict {
    judge_with(resolved, key, token, &open)
}

/// [`judge`] with the second read done by `reopen`. A second answer that differs from the first,
/// or a second open that fails, is `NotServed(CHANGED)`.
fn judge_with(
    resolved: &Resolved,
    key: &Key,
    token: Option<&str>,
    reopen: &dyn Fn(&Path) -> Result<Foreign, NotServed>,
) -> Verdict {
    let (root, index) = match resolved {
        Resolved::NoRepo => return Verdict::NoRepo,
        Resolved::NotServed(reason) => return Verdict::NotServed(reason.clone()),
        Resolved::Served { root, index } => (root, index),
    };
    let Ok(first) = lookup(&index.conn, key, token) else {
        return Verdict::NotServed(UNREADABLE.to_owned());
    };
    if first != Lookup::Found {
        let second = reopen(root)
            .ok()
            .and_then(|again| lookup(&again.conn, key, token).ok());
        if second != Some(first) {
            return Verdict::NotServed(CHANGED.to_owned());
        }
    }
    let position = || {
        let at = index.commit_sha.clone();
        let head = head_sha(root);
        let current = head.as_deref() == Some(at.as_str());
        (at, head, current)
    };
    match first {
        Lookup::Found => Verdict::Ok,
        Lookup::NoKey => {
            let (at, head, current) = position();
            Verdict::NoKey { at, head, current }
        }
        Lookup::NoToken => {
            let (at, head, current) = position();
            Verdict::NoToken { at, head, current }
        }
        Lookup::AmbiguousKey => {
            let (at, head, current) = position();
            Verdict::AmbiguousKey { at, head, current }
        }
        Lookup::AmbiguousToken => {
            let (at, head, current) = position();
            Verdict::AmbiguousToken { at, head, current }
        }
    }
}

/// A file SQLite reads as no database is "not a derived index"; any other failure is unreadable.
fn classify(e: &rusqlite::Error) -> NotServed {
    match e {
        rusqlite::Error::SqliteFailure(f, _)
            if f.code == rusqlite::ffi::ErrorCode::NotADatabase =>
        {
            not_served(NOT_AN_INDEX)
        }
        _ => not_served(UNREADABLE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::derived::{reader, testkit};
    use crate::librarian::identity::key::Key;

    /// A checkout named `target` whose index is built.
    fn target() -> (tempfile::TempDir, std::path::PathBuf) {
        let (tmp, root) = testkit::opted_in(&[
            (".codescout/repo.toml", "name = \"target\"\n"),
            ("docs/a.md", "# A\n"),
        ]);
        drop(reader::open_fresh(&root).unwrap());
        (tmp, root)
    }

    /// `(name, len, mtime)` of every entry of `<root>/.codescout/`, sorted.
    fn listing(root: &Path) -> Vec<(String, u64, std::time::SystemTime)> {
        let mut out: Vec<_> = std::fs::read_dir(root.join(".codescout"))
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                let m = e.metadata().unwrap();
                (
                    e.file_name().to_string_lossy().into_owned(),
                    m.len(),
                    m.modified().unwrap(),
                )
            })
            .collect();
        out.sort();
        let dir = std::fs::metadata(root.join(".codescout")).unwrap();
        out.push((".".to_owned(), 0, dir.modified().unwrap()));
        out
    }

    fn key(s: &str) -> Key {
        Key::parse(s).unwrap()
    }

    /// Two documents (`alpha`, `beta`); `alpha` holds the entry `F-3`.
    fn two_documents() -> testkit::Built {
        testkit::build_files(&[
            ("docs/alpha.md", "## F-3 — first\n\ntext\n"),
            ("docs/trackers/beta.md", "# Beta\n"),
        ])
    }

    #[test]
    fn a_document_key_is_found() {
        let b = two_documents();
        assert_eq!(lookup(&b.conn, &key("alpha"), None).unwrap(), Lookup::Found);
        assert_eq!(lookup(&b.conn, &key("beta"), None).unwrap(), Lookup::Found);
    }

    #[test]
    fn an_unknown_key_is_no_key() {
        let b = two_documents();
        assert_eq!(lookup(&b.conn, &key("gamma"), None).unwrap(), Lookup::NoKey);
        assert_eq!(
            lookup(&b.conn, &key("gamma"), Some("F-3")).unwrap(),
            Lookup::NoKey
        );
    }

    #[test]
    fn a_token_of_the_document_is_found() {
        let b = two_documents();
        assert_eq!(
            lookup(&b.conn, &key("alpha"), Some("F-3")).unwrap(),
            Lookup::Found
        );
    }

    #[test]
    fn an_unknown_token_is_no_token() {
        let b = two_documents();
        assert_eq!(
            lookup(&b.conn, &key("alpha"), Some("F-9")).unwrap(),
            Lookup::NoToken
        );
        assert_eq!(
            lookup(&b.conn, &key("beta"), Some("F-3")).unwrap(),
            Lookup::NoToken,
            "the token belongs to another document"
        );
    }

    #[test]
    fn a_key_that_two_documents_hold_is_ambiguous() {
        let b = testkit::build_files(&[
            ("docs/alpha.md", "## F-3 — first\n"),
            ("docs/x/alpha.md", "# Alpha two\n"),
        ]);
        let problems: i64 = b
            .conn
            .query_row(
                "SELECT count(*) FROM problem WHERE kind = 'duplicate_key' AND \"key\" = 'alpha'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(problems, 1, "precondition: the index records the collision");
        assert_eq!(
            lookup(&b.conn, &key("alpha"), None).unwrap(),
            Lookup::AmbiguousKey
        );
        assert_eq!(
            lookup(&b.conn, &key("alpha"), Some("F-3")).unwrap(),
            Lookup::AmbiguousKey
        );
    }

    /// A folder index `frictions` that defines `FR-1`, two entry documents it owns and a second
    /// folder index `other` that owns one document.
    fn owned() -> testkit::Built {
        testkit::build_files(&[
            ("docs/frictions/README.md", "# Frictions\n\n## FR-1 — one\n"),
            ("docs/frictions/2026-10-01-fr-three.md", "## FR-3 — three\n"),
            ("docs/frictions/2026-11-11-fr-two.md", "## FR-2 — two\n"),
            ("docs/other/README.md", "# Other\n"),
            ("docs/other/2026-01-01-o.md", "## O-1 — o\n"),
        ])
    }

    #[test]
    fn a_token_defined_only_in_an_owned_document_is_found() {
        let b = owned();
        assert_eq!(
            lookup(&b.conn, &key("frictions"), Some("FR-3")).unwrap(),
            Lookup::Found
        );
        assert_eq!(
            lookup(&b.conn, &key("frictions"), Some("FR-2")).unwrap(),
            Lookup::Found
        );
        assert_eq!(
            lookup(&b.conn, &key("frictions"), Some("FR-1")).unwrap(),
            Lookup::Found,
            "the keyed document itself"
        );
    }

    #[test]
    fn a_token_in_two_owned_documents_is_ambiguous() {
        let b = testkit::build_files(&[
            ("docs/logs/README.md", "# Logs\n"),
            ("docs/logs/a-log.md", "## F-1 — a\n"),
            ("docs/logs/b-log.md", "## F-1 — b\n"),
        ]);
        assert_eq!(
            lookup(&b.conn, &key("logs"), Some("F-1")).unwrap(),
            Lookup::AmbiguousToken
        );
    }

    #[test]
    fn a_token_in_the_keyed_document_and_an_owned_one_is_ambiguous() {
        let b = testkit::build_files(&[
            ("docs/logs/README.md", "# Logs\n\n## F-1 — index\n"),
            ("docs/logs/a-log.md", "## F-1 — a\n"),
        ]);
        assert_eq!(
            lookup(&b.conn, &key("logs"), Some("F-1")).unwrap(),
            Lookup::AmbiguousToken
        );
    }

    #[test]
    fn a_token_defined_twice_in_one_owned_document_is_found() {
        let b = testkit::build_files(&[
            ("docs/logs/README.md", "# Logs\n"),
            ("docs/logs/a-log.md", "## F-1 — a\n\n## F-1 — again\n"),
        ]);
        assert_eq!(
            lookup(&b.conn, &key("logs"), Some("F-1")).unwrap(),
            Lookup::Found,
            "one document defines it, however often"
        );
    }

    #[test]
    fn a_token_of_a_document_owned_by_another_key_is_no_token() {
        let b = owned();
        assert_eq!(
            lookup(&b.conn, &key("other"), Some("FR-2")).unwrap(),
            Lookup::NoToken
        );
        assert_eq!(
            lookup(&b.conn, &key("frictions"), Some("O-1")).unwrap(),
            Lookup::NoToken
        );
    }

    #[test]
    fn a_collision_problem_row_alone_makes_the_key_ambiguous() {
        let b = two_documents();
        b.conn
            .execute(
                "INSERT INTO problem (kind, \"key\", rel_paths, origin) \
                 VALUES ('duplicate_key', 'alpha', '[]', 'x')",
                [],
            )
            .unwrap();
        assert_eq!(
            lookup(&b.conn, &key("alpha"), None).unwrap(),
            Lookup::AmbiguousKey
        );
    }

    #[test]
    fn head_sha_reads_the_commit_of_a_checkout() {
        let (_tmp, root) = target();
        let expected = testkit::git(&root, &["rev-parse", "HEAD"]);
        assert_eq!(super::head_sha(&root).as_deref(), Some(expected.trim()));
        let plain = tempfile::tempdir().unwrap();
        assert_eq!(super::head_sha(plain.path()), None);
    }

    /// `#[serial]`: reads the process cwd, which `agent::tests::new_with_relative_path_canonicalizes_home_root`
    /// changes.
    #[test]
    #[serial_test::serial]
    fn a_relative_git_root_is_served() {
        let (_tmp, root) = target();
        let cwd = std::env::current_dir().unwrap();
        let rel = pathdiff_relative(&cwd, &root);
        assert!(rel.is_relative(), "precondition: {rel:?}");
        assert_eq!(
            open(&rel).unwrap().commit_sha,
            super::head_sha(&root).unwrap()
        );
    }

    /// `to` as a path relative to `from`, both absolute.
    fn pathdiff_relative(from: &Path, to: &Path) -> std::path::PathBuf {
        let from: Vec<_> = from.components().collect();
        let to: Vec<_> = to.components().collect();
        let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
        let mut out = std::path::PathBuf::new();
        for _ in common..from.len() {
            out.push("..");
        }
        for c in &to[common..] {
            out.push(c);
        }
        out
    }

    #[test]
    fn open_names_the_commit() {
        let (_tmp, root) = target();
        let foreign = open(&root).unwrap();
        assert_eq!(foreign.commit_sha.len(), 40);
        assert_eq!(foreign.commit_sha, super::head_sha(&root).unwrap());
    }

    #[test]
    fn open_changes_nothing_in_the_target() {
        let (_tmp, root) = target();
        let before = listing(&root);
        let foreign = open(&root).unwrap();
        assert_eq!(listing(&root), before, "files changed while open");
        drop(foreign);
        let after = listing(&root);
        assert_eq!(after, before, "files changed after drop");
        assert!(
            after
                .iter()
                .all(|(n, _, _)| !n.ends_with("-wal") && !n.ends_with("-shm")),
            "a WAL side file exists: {after:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_target_folder_the_user_cannot_write_is_served() {
        use std::os::unix::fs::PermissionsExt;

        /// Restores the mode so the temp dir can be removed.
        struct Restore(std::path::PathBuf);
        impl Drop for Restore {
            fn drop(&mut self) {
                let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
            }
        }

        let (_tmp, root) = target();
        let dir = root.join(".codescout");
        let _restore = Restore(dir.clone());
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let probe = dir.join("probe");
        if std::fs::write(&probe, b"x").is_ok() {
            let _ = std::fs::remove_file(&probe);
            eprintln!("skipped: the mode 555 does not bind this user (root)");
            return;
        }
        assert!(open(&root).is_ok());
    }

    #[test]
    fn an_absent_index_is_not_served() {
        let (_tmp, root) = target();
        std::fs::remove_file(root.join(".codescout/derived.db")).unwrap();
        let err = open(&root).err().expect("not served");
        assert!(err.to_string().contains("no derived index"), "{err}");
        assert!(!err.to_string().contains(root.to_str().unwrap()), "{err}");
    }

    #[test]
    fn a_file_that_is_not_an_index_is_not_served() {
        let (_tmp, root) = target();
        std::fs::write(
            root.join(".codescout/derived.db"),
            "this is plain text and not a sqlite database file at all, 64 bytes".as_bytes(),
        )
        .unwrap();
        let err = open(&root).err().expect("not served");
        assert!(err.to_string().contains("not a derived index"), "{err}");
        assert!(!err.to_string().contains(root.to_str().unwrap()), "{err}");
    }

    #[test]
    fn a_newer_schema_is_not_served() {
        let (_tmp, root) = target();
        let path = root.join(".codescout/derived.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
                .unwrap();
        }
        let err = open(&root).err().expect("not served");
        assert!(err.to_string().contains("schema"), "{err}");
        assert!(!err.to_string().contains(root.to_str().unwrap()), "{err}");
    }

    #[test]
    fn rows_still_in_the_wal_are_not_seen() {
        let (_tmp, root) = target();
        let old = super::head_sha(&root).unwrap();
        let writer = Connection::open(root.join(".codescout/derived.db")).unwrap();
        writer.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
        let changed = writer
            .execute("UPDATE checkout SET commit_sha = ?1", [&"f".repeat(40)])
            .unwrap();
        assert_eq!(changed, 1, "precondition: the update touched the one row");
        let foreign = open(&root).unwrap();
        assert_eq!(foreign.commit_sha, old);
        drop(writer);
    }

    #[test]
    fn a_path_with_uri_metacharacters_is_served() {
        let tmp = tempfile::tempdir().unwrap();
        let odd = tmp.path().join("a b%41?c#d");
        std::fs::create_dir_all(&odd).unwrap();
        let (_t, root) = target();
        std::fs::create_dir_all(odd.join(".codescout")).unwrap();
        std::fs::copy(
            root.join(".codescout/derived.db"),
            odd.join(".codescout/derived.db"),
        )
        .unwrap();
        assert_eq!(
            open(&odd).unwrap().commit_sha,
            super::head_sha(&root).unwrap()
        );
    }

    // --- From a repository name to a verdict -------------------------------------------------

    use crate::librarian::workspace::Umbrella;

    /// A temp folder that holds the checkouts of one test, canonical.
    fn machine() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(tmp.path()).unwrap();
        (tmp, base)
    }

    /// A checkout at `<base>/<rel>` that has opted in, named `name` when one is given, holding
    /// `docs/a.md`; its derived index is built when `index`. The scan never enters a folder named
    /// `target` or `node_modules`, so no fixture folder is named so.
    fn checkout(base: &Path, rel: &str, name: Option<&str>, index: bool) -> PathBuf {
        checkout_with(base, rel, name, &[("docs/a.md", "# A\n")], index)
    }

    /// [`checkout`] holding `files`.
    fn checkout_with(
        base: &Path,
        rel: &str,
        name: Option<&str>,
        files: &[(&str, &str)],
        index: bool,
    ) -> PathBuf {
        let root = base.join(rel);
        let ignore = format!("{}\n", super::super::guard::IGNORE_LINE);
        let toml = name.map(|n| format!("name = \"{n}\"\n"));
        let mut all: Vec<(&str, &str)> = vec![(".gitignore", ignore.as_str())];
        if let Some(t) = &toml {
            all.push((".codescout/repo.toml", t.as_str()));
        }
        all.extend_from_slice(files);
        testkit::committed_checkout(&root, &all);
        if index {
            drop(reader::open_fresh(&root).unwrap());
        }
        root
    }

    fn name(s: &str) -> RepoName {
        RepoName::parse(s).unwrap()
    }

    fn umbrella(members: &[&Path]) -> WorkspaceConfig {
        WorkspaceConfig {
            umbrellas: vec![Umbrella {
                name: "u".to_owned(),
                members: members.iter().map(|m| m.to_path_buf()).collect(),
            }],
            ..WorkspaceConfig::default()
        }
    }

    /// Limits under which the scan visits its roots only and so finds no checkout below them.
    fn roots_only() -> ScanLimits {
        ScanLimits {
            max_depth: 0,
            ..ScanLimits::default()
        }
    }

    /// The checkouts [`locate_within`] finds under the default limits.
    fn located(this_root: &Path, ws: &WorkspaceConfig, name: &RepoName) -> Vec<PathBuf> {
        locate_within(this_root, ws, name, &ScanLimits::default()).0
    }

    #[test]
    fn an_umbrella_member_is_found_by_its_declared_name() {
        let (_tmp, base) = machine();
        let home = checkout(&base, "home", Some("home"), false);
        let member = checkout(&base, "far/away/target", Some("target"), false);
        let ws = umbrella(&[&home, &member]);
        let (found, _) = locate_within(&home, &ws, &name("target"), &roots_only());
        assert_eq!(found, vec![member], "found without a scan");
    }

    #[test]
    fn a_name_found_in_a_scan_folder_but_in_no_umbrella_is_found() {
        let (_tmp, base) = machine();
        let home = checkout(&base, "home", Some("home"), false);
        let other = checkout(&base, "other", Some("other"), false);
        let target = checkout(&base, "there", Some("target"), false);
        let ws = umbrella(&[&home, &other]);
        assert_eq!(located(&home, &ws, &name("target")), vec![target]);
    }

    #[test]
    fn an_umbrella_member_comes_before_a_scan_folder_checkout_of_the_same_name() {
        let (_tmp, base) = machine();
        let home = checkout(&base, "home", Some("home"), false);
        let scanned = checkout(&base, "b-target", Some("target"), false);
        let member = checkout(&base, "z/target", Some("target"), false);
        let ws = umbrella(&[&home, &member]);
        assert!(
            scanned < member,
            "precondition: the scan alone sorts the member last"
        );
        assert_eq!(located(&home, &ws, &name("target")), vec![member, scanned]);
    }

    #[test]
    fn a_linked_worktree_of_the_target_resolves_to_its_main_checkout() {
        let (_tmp, main, wt, _) = testkit::linked_worktree(&[
            (".codescout/repo.toml", "name = \"target\"\n"),
            ("docs/a.md", "# A\n"),
        ]);
        let (_tmp2, base) = machine();
        let home = checkout(&base, "home", Some("home"), false);
        let ws = umbrella(&[&home, &wt]);
        assert_eq!(located(&home, &ws, &name("target")), vec![main.clone()]);
        let (found, _) = locate_within(&home, &ws, &name("target"), &roots_only());
        assert_eq!(found, vec![main], "the umbrella member alone");
    }

    #[test]
    fn a_repository_with_no_declared_name_is_no_repo() {
        let (_tmp, base) = machine();
        let home = checkout(&base, "home", Some("home"), false);
        let unnamed = checkout(&base, "there", None, true);
        let ws = umbrella(&[&home, &unnamed]);
        assert!(located(&home, &ws, &name("target")).is_empty());
        assert!(matches!(
            resolve_repo(&home, &ws, &name("target")),
            Resolved::NoRepo
        ));
    }

    #[test]
    fn no_workspace_still_finds_a_sibling_checkout() {
        let (_tmp, base) = machine();
        let home = checkout(&base, "home", Some("home"), false);
        let target = checkout(&base, "there", Some("target"), true);
        let ws = WorkspaceConfig::default();
        assert_eq!(located(&home, &ws, &name("target")), vec![target.clone()]);
        match resolve_repo(&home, &ws, &name("target")) {
            Resolved::Served { root, index } => {
                assert_eq!(root, target);
                assert_eq!(index.commit_sha, super::head_sha(&target).unwrap());
            }
            _ => panic!("not served"),
        }
    }

    #[test]
    fn a_copy_of_the_citing_repository_is_found_but_the_citing_checkout_is_not() {
        let (_tmp, base) = machine();
        let home = checkout(&base, "home", Some("home"), false);
        let copy = checkout(&base, "home-copy", Some("home"), false);
        let ws = umbrella(&[&home]);
        assert_eq!(located(&home, &ws, &name("home")), vec![copy]);
    }

    #[test]
    fn a_citing_linked_worktree_never_finds_itself_or_its_main_checkout() {
        let (_tmp, main, wt, _) = testkit::linked_worktree(&[
            (".codescout/repo.toml", "name = \"home\"\n"),
            ("docs/a.md", "# A\n"),
        ]);
        let ws = umbrella(&[&main]);
        assert!(
            located(&wt, &ws, &name("home")).is_empty(),
            "{:?}",
            located(&wt, &ws, &name("home"))
        );
    }

    #[test]
    fn a_citing_linked_worktree_finds_a_sibling_of_its_main_checkout() {
        let (_tmp, main, wt, _) = testkit::linked_worktree(&[
            (".codescout/repo.toml", "name = \"home\"\n"),
            ("docs/a.md", "# A\n"),
        ]);
        let base = main.parent().unwrap();
        let target = checkout(base, "there", Some("target"), false);
        let ws = WorkspaceConfig::default();
        assert_eq!(located(&wt, &ws, &name("target")), vec![target]);
    }

    #[test]
    fn a_member_that_does_not_exist_or_cannot_be_named_is_skipped() {
        let (_tmp, base) = machine();
        let home = checkout(&base, "home", Some("home"), false);
        let gone = base.join("gone");
        let broken = checkout_with(
            &base,
            "broken",
            None,
            &[(".codescout/repo.toml", "name = [unclosed\n")],
            false,
        );
        let plain = base.join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        let target = checkout(&base, "there", Some("target"), false);
        let ws = umbrella(&[&home, &gone, &broken, &plain, &target]);
        let (found, _) = locate_within(&home, &ws, &name("target"), &roots_only());
        assert_eq!(found, vec![target]);
    }

    #[test]
    fn a_bounded_scan_that_finds_nothing_is_not_served_and_an_exhaustive_one_is_no_repo() {
        let (_tmp, base) = machine();
        let home = checkout(&base, "home", Some("home"), false);
        checkout(&base, "other", Some("other"), false);
        let ws = WorkspaceConfig::default();
        let bounded = ScanLimits {
            max_dirs: 1,
            ..ScanLimits::default()
        };
        match resolve_within(&home, &ws, &name("target"), &bounded) {
            Resolved::NotServed(reason) => {
                assert!(reason.contains("limit"), "{reason}");
                assert!(!reason.contains(base.to_str().unwrap()), "{reason}");
            }
            Resolved::NoRepo => panic!("a bounded scan is no proof of absence"),
            Resolved::Served { .. } => panic!("served"),
        }
        assert!(matches!(
            resolve_within(&home, &ws, &name("target"), &ScanLimits::default()),
            Resolved::NoRepo
        ));
    }

    #[test]
    fn a_scan_stopped_only_by_the_depth_limit_counts_as_exhaustive() {
        let (_tmp, base) = machine();
        let home = checkout(&base, "home", Some("home"), false);
        checkout(&base, "other", Some("other"), false);
        let ws = WorkspaceConfig::default();
        let shallow = ScanLimits {
            max_depth: 1,
            ..ScanLimits::default()
        };
        let report = find_named(&name("target"), &scan_roots_for(&home, Some(&ws)), &shallow);
        assert_eq!(
            report.bounded_by,
            Some(Bound::Depth),
            "precondition: `docs/` lies below the depth limit"
        );
        assert!(matches!(
            resolve_within(&home, &ws, &name("target"), &shallow),
            Resolved::NoRepo
        ));
    }

    #[test]
    fn the_scan_does_not_run_when_an_umbrella_member_is_served() {
        let (_tmp, base) = machine();
        let home = checkout(&base, "home", Some("home"), false);
        let member = checkout(&base, "far/away/target", Some("target"), true);
        let ws = umbrella(&[&home, &member]);
        let scans = std::cell::Cell::new(0);
        let counted = |n: &RepoName, roots: &[PathBuf], l: &ScanLimits| {
            scans.set(scans.get() + 1);
            find_named(n, roots, l)
        };
        let resolved = resolve_with(
            &home,
            &ws,
            &name("target"),
            &ScanLimits::default(),
            &counted,
        );
        match resolved {
            Resolved::Served { root, .. } => assert_eq!(root, member),
            _ => panic!("not served"),
        }
        assert_eq!(scans.get(), 0, "a served member needs no scan");
    }

    #[test]
    fn the_scan_runs_when_the_umbrella_member_is_not_served_and_a_served_clone_answers() {
        let (_tmp, base) = machine();
        let home = checkout(&base, "home", Some("home"), false);
        let member = checkout(&base, "far/away/target", Some("target"), false);
        let clone = checkout(&base, "clone", Some("target"), true);
        let ws = umbrella(&[&home, &member]);
        let scans = std::cell::Cell::new(0);
        let counted = |n: &RepoName, roots: &[PathBuf], l: &ScanLimits| {
            scans.set(scans.get() + 1);
            find_named(n, roots, l)
        };
        let resolved = resolve_with(
            &home,
            &ws,
            &name("target"),
            &ScanLimits::default(),
            &counted,
        );
        match resolved {
            Resolved::Served { root, .. } => assert_eq!(root, clone),
            _ => panic!("not served"),
        }
        assert_eq!(scans.get(), 1, "the scan ran once");
    }

    #[test]
    fn no_repo_is_judged_no_repo() {
        assert_eq!(judge(&Resolved::NoRepo, &key("a"), None), Verdict::NoRepo);
        assert_eq!(
            judge(&Resolved::NoRepo, &key("a"), Some("F-1")),
            Verdict::NoRepo
        );
    }

    #[test]
    fn a_target_that_has_not_opted_in_or_has_no_index_is_not_served() {
        let (_tmp, base) = machine();
        let home = checkout(&base, "home", Some("home"), false);
        let target = base.join("there");
        testkit::committed_checkout(
            &target,
            &[
                (".codescout/repo.toml", "name = \"target\"\n"),
                ("docs/a.md", "# A\n"),
            ],
        );
        let ws = WorkspaceConfig::default();
        let resolved = resolve_repo(&home, &ws, &name("target"));
        match &resolved {
            Resolved::NotServed(reason) => assert_eq!(reason, NO_INDEX),
            _ => panic!("served or no repo"),
        }
        assert_eq!(
            judge(&resolved, &key("a"), None),
            Verdict::NotServed(NO_INDEX.to_owned())
        );
    }

    /// The home checkout and a sibling `target` (holding `files`, its index built), resolved.
    fn served(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf, Resolved) {
        let (tmp, base) = machine();
        let home = checkout(&base, "home", Some("home"), false);
        let target = checkout_with(&base, "there", Some("target"), files, true);
        let resolved = resolve_repo(&home, &WorkspaceConfig::default(), &name("target"));
        assert!(matches!(resolved, Resolved::Served { .. }), "precondition");
        (tmp, target, resolved)
    }

    #[test]
    fn a_known_key_is_ok() {
        let (_tmp, _target, resolved) = served(&[("docs/a.md", "## F-1 — one\n")]);
        assert_eq!(judge(&resolved, &key("a"), None), Verdict::Ok);
        assert_eq!(judge(&resolved, &key("a"), Some("F-1")), Verdict::Ok);
    }

    #[test]
    fn an_unknown_key_at_head_is_a_current_no_key() {
        let (_tmp, target, resolved) = served(&[("docs/a.md", "## F-1 — one\n")]);
        let head = super::head_sha(&target).unwrap();
        assert_eq!(
            judge(&resolved, &key("zzz"), None),
            Verdict::NoKey {
                at: head.clone(),
                head: Some(head.clone()),
                current: true
            }
        );
        assert_eq!(
            judge(&resolved, &key("a"), Some("F-9")),
            Verdict::NoToken {
                at: head.clone(),
                head: Some(head),
                current: true
            }
        );
    }

    #[test]
    fn an_unknown_key_in_an_older_index_is_a_not_current_no_key() {
        let (_tmp, target, resolved) = served(&[("docs/a.md", "# A\n")]);
        let old = super::head_sha(&target).unwrap();
        std::fs::write(target.join("docs/b.md"), "# B\n").unwrap();
        testkit::git(&target, &["add", "-A"]);
        testkit::git(
            &target,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "--quiet",
                "-m",
                "later",
            ],
        );
        assert_ne!(super::head_sha(&target).unwrap(), old, "precondition");
        assert_eq!(
            judge(&resolved, &key("b"), None),
            Verdict::NoKey {
                at: old,
                head: super::head_sha(&target),
                current: false
            }
        );
    }

    #[test]
    fn an_ambiguous_token_and_an_ambiguous_key_are_told_apart() {
        let (_tmp, target, resolved) = ambiguous();
        let head = super::head_sha(&target).unwrap();
        assert_eq!(
            judge(&resolved, &key("logs"), Some("F-1")),
            Verdict::AmbiguousToken {
                at: head.clone(),
                head: Some(head.clone()),
                current: true
            }
        );
        assert_eq!(
            judge(&resolved, &key("alpha"), None),
            Verdict::AmbiguousKey {
                at: head.clone(),
                head: Some(head),
                current: true
            }
        );
    }

    #[test]
    fn an_ambiguous_answer_in_an_older_index_is_not_current() {
        let (_tmp, target, resolved) = ambiguous();
        let old = super::head_sha(&target).unwrap();
        std::fs::write(target.join("docs/later.md"), "# Later\n").unwrap();
        testkit::git(&target, &["add", "-A"]);
        testkit::git(
            &target,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "--quiet",
                "-m",
                "later",
            ],
        );
        let head = super::head_sha(&target);
        assert_ne!(head.as_deref(), Some(old.as_str()), "precondition");
        assert_eq!(
            judge(&resolved, &key("alpha"), None),
            Verdict::AmbiguousKey {
                at: old.clone(),
                head: head.clone(),
                current: false
            }
        );
        assert_eq!(
            judge(&resolved, &key("logs"), Some("F-1")),
            Verdict::AmbiguousToken {
                at: old,
                head,
                current: false
            }
        );
    }

    /// A target whose `alpha` is held by two documents and whose `logs` owns two definitions of
    /// `F-1`.
    fn ambiguous() -> (tempfile::TempDir, PathBuf, Resolved) {
        served(&[
            ("docs/alpha.md", "# Alpha\n"),
            ("docs/x/alpha.md", "# Alpha two\n"),
            ("docs/logs/README.md", "# Logs\n"),
            ("docs/logs/a-log.md", "## F-1 — a\n"),
            ("docs/logs/b-log.md", "## F-1 — b\n"),
        ])
    }

    #[test]
    fn an_ambiguous_answer_that_a_second_read_confirms_stays() {
        let (_tmp, target, resolved) = ambiguous();
        let reads = std::cell::Cell::new(0);
        let reopen = |root: &Path| {
            reads.set(reads.get() + 1);
            assert_eq!(root, target.as_path());
            open(root)
        };
        assert!(
            matches!(
                judge_with(&resolved, &key("alpha"), None, &reopen),
                Verdict::AmbiguousKey { current: true, .. }
            ),
            "a key"
        );
        assert!(
            matches!(
                judge_with(&resolved, &key("logs"), Some("F-1"), &reopen),
                Verdict::AmbiguousToken { current: true, .. }
            ),
            "a token"
        );
        assert_eq!(reads.get(), 2, "one second read per citation");
    }

    #[test]
    fn an_ambiguous_answer_that_a_second_read_does_not_confirm_is_not_served() {
        let (_tmp, _target, resolved) = ambiguous();
        let (_tmp2, other, _) = served(&[
            ("docs/alpha.md", "# Alpha\n"),
            ("docs/logs/README.md", "# Logs\n"),
            ("docs/logs/a-log.md", "## F-1 — a\n"),
        ]);
        let changed = Verdict::NotServed("index changed while it was read".to_owned());
        assert_eq!(
            judge_with(&resolved, &key("alpha"), None, &|_| open(&other)),
            changed
        );
        assert_eq!(
            judge_with(&resolved, &key("logs"), Some("F-1"), &|_| open(&other)),
            changed
        );
    }

    #[test]
    fn a_missing_answer_that_a_second_read_does_not_confirm_is_not_served() {
        let (_tmp, _target, resolved) = served(&[("docs/a.md", "# A\n")]);
        let (_tmp2, other, _) = served(&[("docs/zzz.md", "# Z\n")]);
        let changed = judge_with(&resolved, &key("zzz"), None, &|_| open(&other));
        assert_eq!(
            changed,
            Verdict::NotServed("index changed while it was read".to_owned())
        );
        let failed = judge_with(&resolved, &key("zzz"), None, &|_| {
            Err(not_served(UNREADABLE))
        });
        assert_eq!(
            failed,
            Verdict::NotServed("index changed while it was read".to_owned())
        );
    }

    #[test]
    fn a_missing_answer_that_a_second_read_confirms_stays() {
        let (_tmp, target, resolved) = served(&[("docs/a.md", "# A\n")]);
        let reads = std::cell::Cell::new(0);
        let verdict = judge_with(&resolved, &key("zzz"), None, &|root| {
            reads.set(reads.get() + 1);
            assert_eq!(root, target.as_path());
            open(root)
        });
        assert!(
            matches!(verdict, Verdict::NoKey { current: true, .. }),
            "{verdict:?}"
        );
        assert_eq!(reads.get(), 1, "one second read");
    }

    #[test]
    fn a_found_answer_needs_no_second_read() {
        let (_tmp, _target, resolved) = served(&[("docs/a.md", "# A\n")]);
        let verdict = judge_with(&resolved, &key("a"), None, &|_| panic!("a second read"));
        assert_eq!(verdict, Verdict::Ok);
    }
}
