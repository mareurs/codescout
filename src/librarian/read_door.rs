//! The read door: the one way librarian code reads the CONTENT of a file that a repository or the
//! catalog names.
//!
//! **Invariant.** *The librarian hands the bytes of a file that a repository or the catalog names
//! (to a caller, to the chunk table or to an embedder) only if the file, AS OPENED, lies inside
//! the root [`crate::librarian::util::door_root`] names for its spelling and is not on the read
//! deny-list. When no root can be named, it reads only a spelling that crosses no symbolic link
//! at all.*
//!
//! The root is the WRITE door's root, so the librarian reads only where it would write: there is
//! one notion of "inside", decided in one function, and the seven-round layout table of the write
//! door (`door_table` in `tools/link_dir_tests.rs`) carries over. The one deliberate difference
//! from the write door is the leaf rule: a leaf link that resolves INSIDE is read, because its
//! bytes are the repository's own; the write door refuses every leaf link because a write would
//! go through it. The table that pins every read site to this one verdict is
//! `tools/read_door_tests.rs`.
//!
//! **The deny-list is a second layer, always on.** [`validate_read_path`] is called with
//! `PathSecurityConfig::default()`, NOT the project's config: `[security] profile = "root"` lives
//! in a file a repository (or the agent) can write, so honouring it would let a repository switch
//! the layer off. It only matters where a judged root contains a credentials location (a managed
//! root that is a home directory); containment refuses every other case first.
//!
//! **Opened once, then judged.** [`ReadDoor::bytes`] opens the path (following its links once),
//! requires a regular file, and judges the OPENED FILE's location: on Linux the descriptor's own
//! path (`/proc/self/fd/N`, the kernel's record of where the opened inode lives, which no later
//! swap of a link in the spelling changes); elsewhere, or with no `/proc`, the canonicalized
//! spelling. It then requires the judged path to name the opened inode by its OWN `st_dev` and
//! `st_ino` (`symlink_metadata`: a canonical path is never a link, so following one there was
//! the hole review round 1 found, a leaf swapped inside for the judgement and back for the check),
//! and reads from the descriptor it opened, never reopening by path, with a fallible allocation.
//! On Linux that closes the race between the check and the read. On the fallback path it is
//! closed for a swap of the LEAF, not for a swap of a PARENT directory to an inside directory for
//! the judgement and back afterwards (the canonical path then resolves through the restored link
//! to the opened inode). What is not covered anywhere: a HARD link to an outside file placed
//! inside the repository (same inode, inside path; `git checkout` cannot create one, and a process
//! that can create one can already read the target) and a bind mount the operator made. A
//! concurrent change of DIRECTORY links in the spelling can at worst make the judging root the
//! confinement root instead of a nested repository; the bytes are then still inside what the
//! caller manages. **macOS takes the fallback path (`F_GETPATH` is not wired) and was not run.
//! Windows has no stable file index in `std`, so there the door judges and then reads with a race
//! window, and it is unverified (decision D9).** A refusal names the spelling and the repository
//! root, never the resolved location outside it.
//!
//! **Bytes the catalog already stored** (chunk text, a title) were read by an older walk;
//! [`ReadDoor::refusal`] asks the same question of the file as it is now, without opening it, so
//! a site that returns stored text can withhold it. A dangling leaf link is refused there: where
//! it pointed cannot be judged.
//!
//! Every production read of file content in `src/librarian` goes through this module; the source
//! gate `no_librarian_production_read_bypasses_the_read_door` (below) fails when one does not, and
//! lists, with a reason each, the few reads of files no repository names.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use crate::librarian::tools::LibrarianRecoverableError;

/// Why a read through the door did not return bytes.
#[derive(Debug)]
pub(crate) enum ReadError {
    /// The door refused the file: it resolves outside its repository, it is on the deny-list, it
    /// is not a regular file, or it changed between the open and the check. A
    /// `LibrarianRecoverableError` naming the path and the reason, never the content.
    Refused(anyhow::Error),
    /// The OS refused to open or read it (missing, permission, not UTF-8): what `std::fs` said.
    Io(std::io::Error),
}

impl ReadError {
    /// The error as an `anyhow::Error`, keeping a refusal downcastable to
    /// `LibrarianRecoverableError` (so it stays recoverable at the tool boundary).
    pub(crate) fn into_anyhow(self) -> anyhow::Error {
        match self {
            ReadError::Refused(e) => e,
            // A row can outlive its file (a removed worktree, a move outside the librarian), and
            // the caller then holds a stale id: an expected failure, so it stays recoverable and
            // says how to find the live row. Other OS failures stay hard errors.
            ReadError::Io(e) if e.kind() == std::io::ErrorKind::NotFound => {
                LibrarianRecoverableError::with_hint(
                    e.to_string(),
                    "the catalog row points at a file that is not on disk. Find the live row with \
                     doc(action=\"find\", filter={\"rel_path\": {\"contains\": \"<file name>\"}}, \
                     include_archived=true)",
                )
            }
            ReadError::Io(e) => e.into(),
        }
    }

    pub(crate) fn is_refusal(&self) -> bool {
        matches!(self, ReadError::Refused(_))
    }
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::Refused(e) => write!(f, "{e:#}"),
            ReadError::Io(e) => write!(f, "{e}"),
        }
    }
}

/// The door, for one caller's roots. Build one per tool call (or per walk) and reuse it: it
/// remembers its verdict for each `(spelling, resolved path)` it has judged. The judgement walks
/// the spelling's ancestors and asks the deny-list. The list is resolved once per door (about 270
/// `readlink` calls), not once per file; a `doctor` run that reads every row several times pays
/// for the judgement once per file; the open-then-verify read itself is
/// never cached.
#[derive(Debug)]
pub(crate) struct ReadDoor {
    roots: Vec<PathBuf>,
    judged: parking_lot::Mutex<HashMap<(PathBuf, PathBuf), Option<String>>>,
    /// Successful reads, kept only after [`ReadDoor::cache_reads`]; `None` is the default.
    memo: parking_lot::Mutex<Option<HashMap<PathBuf, std::sync::Arc<[u8]>>>>,
    /// The read deny list, resolved at the first judgement and kept for the door's lifetime.
    /// Resolving it is the cost of one `readlink` per entry ancestor (about 270), so it is paid
    /// once per door and not once per file.
    deny: std::sync::OnceLock<crate::util::path_security::ReadDenyList>,
}

impl ReadDoor {
    /// `roots` are the caller's managed roots (`tools::managed_roots`), or the walk's root, or
    /// empty where the caller has none: the same input the write door takes.
    pub(crate) fn new(roots: Vec<PathBuf>) -> Self {
        Self {
            roots,
            judged: parking_lot::Mutex::new(HashMap::new()),
            memo: parking_lot::Mutex::new(None),
            deny: std::sync::OnceLock::new(),
        }
    }

    /// The file's bytes, if the door admits it (see the module doc for the order of the steps).
    ///
    /// Never served from memory unless [`Self::cache_reads`] was called on this door.
    pub(crate) fn bytes(&self, path: &Path) -> Result<Vec<u8>, ReadError> {
        if let Some(hit) = self.memo.lock().as_ref().and_then(|m| m.get(path)) {
            return Ok(hit.to_vec());
        }
        let bytes = read_verified(path, |real| self.judge(path, real))?;
        if let Some(memo) = self.memo.lock().as_mut() {
            memo.insert(path.to_path_buf(), std::sync::Arc::from(bytes.as_slice()));
        }
        Ok(bytes)
    }

    /// Remember every successful read for the rest of this door's life, so a run that reads the
    /// same files many times (`doctor`'s report: about 25 scans, 93,883 opens of 6,617 files,
    /// measured 2026-10-30) opens each once.
    ///
    /// For a READ-ONLY run only. A door that feeds a write must not turn this on: the write
    /// has to start from the file as it is now. A refusal or a missing file is never
    /// remembered, so it is asked, and judged, again each time.
    pub(crate) fn cache_reads(&self) {
        self.memo.lock().get_or_insert_with(HashMap::new);
    }

    /// How many files the memo holds; `0` while it is off.
    #[cfg(test)]
    pub(crate) fn remembered(&self) -> usize {
        self.memo.lock().as_ref().map_or(0, |m| m.len())
    }

    /// [`Self::bytes`] as UTF-8 text; invalid UTF-8 is `ReadError::Io(InvalidData)`, as
    /// `std::fs::read_to_string` reports it.
    pub(crate) fn text(&self, path: &Path) -> Result<String, ReadError> {
        utf8(self.bytes(path)?)
    }

    /// For a read-modify-write verb: the write door's leaf rule first (a leaf link is never
    /// written through, so it is not read either), then [`Self::text`]. Refusing BEFORE the read
    /// is what keeps an error built from the content (a parse error, a list of headings) from
    /// reaching the caller for a file the write would refuse anyway.
    pub(crate) fn text_for_write(&self, path: &Path) -> Result<String, ReadError> {
        // The write door's leaf rule, worded as a read-door refusal: the write door's own message
        // names where the link points, which for a link out of the repository says that the
        // target exists and where (review round 2, R2-9).
        if crate::librarian::util::refuse_write_through_symlink(path).is_err() {
            return Err(ReadError::Refused(refused(
                path,
                "it is a symbolic link, and a write never goes through one (move or delete the \
                 link itself, or edit the file it names under that file's own path)",
            )));
        }
        self.text(path)
    }

    /// Would the door read `path` now? `None` when it would. For a site that returns bytes the
    /// catalog already holds (stored chunk text, a stored title) without opening the file. A
    /// missing plain path is judged where it would be; a dangling leaf link is refused.
    ///
    /// A stored path that is the lossy (U+FFFD) record of a name that is not valid UTF-8 is judged
    /// like any missing path, not refused: refusing it hid every ordinary file below a non-UTF-8
    /// name (review round 3, R3-6). Its text is judged where it was ingested: the walk read the
    /// real name through this door, and a pre-fix row is judged by the reindex's removal predicate
    /// ([`Self::stored_path_is_risky`]).
    pub(crate) fn refusal(&self, path: &Path) -> Option<anyhow::Error> {
        let real = match std::fs::canonicalize(path) {
            Ok(r) => r,
            Err(_) => {
                let is_link = std::fs::symlink_metadata(path)
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false);
                if is_link {
                    return Some(refused(
                        path,
                        "it is a symbolic link whose target does not exist, so where it pointed \
                         cannot be judged",
                    ));
                }
                crate::librarian::util::resolve_through_existing_ancestor(path)
            }
        };
        self.judge(path, &real).err()
    }

    /// May a STORED row at `path` hold text from outside its repository? The reindex asks this of
    /// every row it removes or keeps, and elides the audit values of a risky one (the invariant in
    /// `indexer::index_repo_sync`). True when any of these holds:
    ///
    /// * the door refuses the path now ([`Self::refusal`]);
    /// * a component of the path below its door root is a symbolic link that DANGLES, the leaf or
    ///   any parent directory: where it pointed when the row was read cannot be judged (review
    ///   round 3, R3-1: a pre-fix row below a directory link whose target was removed);
    /// * the path is the lossy (U+FFFD) record of a name that is not valid UTF-8 and names nothing
    ///   (round 2, R2-2): the file it was read from cannot be found to be judged.
    ///
    /// Not risky: a path that crosses only links that resolve inside the root and off the
    /// deny-list. Such a link is a second name for a repository file (round 3, R3-7).
    pub(crate) fn stored_path_is_risky(&self, path: &Path) -> bool {
        if self.refusal(path).is_some() {
            return true;
        }
        let names_nothing = std::fs::symlink_metadata(path).is_err();
        if names_nothing && path.to_string_lossy().contains('\u{FFFD}') {
            return true;
        }
        let root = crate::librarian::util::door_root(&self.roots, path);
        path.ancestors()
            .take_while(|a| match &root {
                Some(r) => a.starts_with(r) && a != r,
                None => a.parent().is_some(),
            })
            .any(|a| {
                std::fs::symlink_metadata(a).is_ok_and(|m| m.file_type().is_symlink())
                    && std::fs::canonicalize(a).is_err()
            })
    }

    /// The judgement, on the path the OS resolved (`real`), against the root the SPELLING names.
    /// Remembered per `(spelling, real)` for the door's lifetime (one tool call or walk), so a run
    /// that reads a file several times judges it once; the open-then-verify steps around it are
    /// repeated on every read.
    fn judge(&self, spelled: &Path, real: &Path) -> anyhow::Result<()> {
        let key = (spelled.to_path_buf(), real.to_path_buf());
        let cached = self.judged.lock().get(&key).cloned();
        let why = match cached {
            Some(why) => why,
            None => {
                let why = self.verdict(spelled, real);
                self.judged.lock().insert(key, why.clone());
                why
            }
        };
        match why {
            Some(why) => Err(refused(spelled, &why)),
            None => Ok(()),
        }
    }

    /// `None` when the door admits `real` for `spelled`, else the reason it refuses.
    fn verdict(&self, spelled: &Path, real: &Path) -> Option<String> {
        match crate::librarian::util::door_root(&self.roots, spelled) {
            Some(root) => {
                let root_real = crate::librarian::util::resolve_through_existing_ancestor(&root);
                let climbs = real.components().any(|c| matches!(c, Component::ParentDir));
                if climbs || !real.starts_with(&root_real) {
                    // The repository root is named; the resolved location outside it is not (it would
                    // tell the caller that the target exists, and where).
                    return Some("it resolves outside the repository root".to_string());
                }
            }
            None => {
                // No managed root contains the spelling and no repository is above it, so there
                // is nothing to judge a link against: read only a spelling that crosses no link.
                // Compared on `real`, the path the inode check ties to the opened file, not on a
                // fresh `lstat` that a swap could answer differently.
                let lexical: PathBuf = spelled.components().collect();
                if !crate::librarian::windows_spelling::agrees(real, &lexical) {
                    return Some(
                        "it reaches its file through a symbolic link, and no managed root or \
                         repository contains it to judge the link against"
                            .to_string(),
                    );
                }
            }
        }
        if self
            .deny
            .get_or_init(crate::util::path_security::ReadDenyList::resolve)
            .refuses(real)
        {
            return Some(DENIED.to_string());
        }
        None
    }
}

/// The catalog fields of a row that a walk took from its FILE (frontmatter, first heading). A
/// surface that prints a row whose file the door refuses withholds these, or, where the row's mere
/// presence answers a question about them (a filter, a ranking, a status-based hiding), drops the
/// row while it still holds them.
pub(crate) const ROW_FIELDS_FROM_FILE: &[&str] = &[
    "title",
    "kind",
    "status",
    "owners",
    "tags",
    "topic",
    "time_scope",
];

/// Does `row` still hold values a walk took from its file? `false` for a row the indexer cleared
/// (`kind`/`status` `unknown`, everything else empty), which then has nothing to leak.
pub(crate) fn holds_file_values(row: &crate::librarian::catalog::artifact::ArtifactRow) -> bool {
    row.title.is_some()
        || !row.owners.is_empty()
        || !row.tags.is_empty()
        || row.topic.is_some()
        || row.time_scope.is_some()
        || row.kind != "unknown"
        || row.status != "unknown"
}
/// Is `row` exactly what `indexer::clear_kept_row` leaves: no file values, no content hash, no
/// mtime? A walk always records a hash and an mtime for a file it read, so an indexed row is never
/// mistaken for a cleared one.
pub(crate) fn cleared_by_the_read_door(
    row: &crate::librarian::catalog::artifact::ArtifactRow,
) -> bool {
    !holds_file_values(row) && row.file_sha256.is_empty() && row.file_mtime == 0
}

/// Would a listing leak `row`'s stored fields? `Some(refusal)` when the door refuses its file AND
/// it still holds file values: such a row is dropped from listings (`doc(find)`, `gather`'s
/// artifacts, `workspace_state_at`) until the next reindex clears or reclaims it.
pub(crate) fn listing_refusal(
    door: &ReadDoor,
    row: &crate::librarian::catalog::artifact::ArtifactRow,
) -> Option<anyhow::Error> {
    if !holds_file_values(row) {
        return None;
    }
    door.refusal(&row.abs_path)
}

/// Null every `ROW_FIELDS_FROM_FILE` key present in `obj` and say why in `withheld`.
pub(crate) fn withhold_row_fields(obj: &mut serde_json::Value, why: &anyhow::Error) {
    for k in ROW_FIELDS_FROM_FILE {
        if obj.get(*k).is_some() {
            obj[*k] = serde_json::Value::Null;
        }
    }
    obj["withheld"] = serde_json::json!(format!("{why:#}"));
}

/// The read deny-list, as `read_file` applies it, with the DEFAULT profile (see the module doc).
/// A path that is not valid UTF-8 is checked through its lossy spelling, which matches no entry;
/// with a non-UTF-8 home the layer is therefore blind (containment still applies).
fn deny_listed(real: &Path) -> bool {
    crate::util::path_security::ReadDenyList::resolve().refuses(real)
}
/// The door for a catalog-level reader, which takes no `ToolContext`: the managed roots the
/// calling tool armed on the catalog (`Catalog::arm_write_roots`), or none, in which case each
/// path is judged against the repository it spells.
pub(crate) fn for_catalog(cat: &crate::librarian::catalog::Catalog) -> ReadDoor {
    ReadDoor::new(cat.write_roots())
}
/// The door for a reader that holds only a PROJECT root (a project config file, a policy file):
/// the active-project part of `tools::managed_roots`, the project's git root first and then the
/// project itself, so a file such a reader names is judged as every other site would judge it.
pub(crate) fn for_project(project_root: &Path) -> ReadDoor {
    let mut roots = Vec::new();
    if let Some(git) = crate::librarian::current_project::lookup_git_root(project_root) {
        roots.push(git);
    }
    if !roots.iter().any(|r| r == project_root) {
        roots.push(project_root.to_path_buf());
    }
    ReadDoor::new(roots)
}

/// Read an AGENT-named path (`doc(augment)`'s `params_path`): the deny-list only, as `read_file`
/// applies it, with the same open-then-verify read. Not a containment check, by decision D5: the
/// documented use is a JSON file the agent wrote to a scratch or temp directory.
pub(crate) fn read_agent_named_text(path: &Path) -> Result<String, ReadError> {
    utf8(read_verified(path, |real| {
        if deny_listed(real) {
            return Err(refused(path, DENIED));
        }
        Ok(())
    })?)
}

/// The deny-list refusal, naming no location.
const DENIED: &str = "it resolves to a protected location on the read deny-list";

fn utf8(bytes: Vec<u8>) -> Result<String, ReadError> {
    String::from_utf8(bytes).map_err(|e| {
        ReadError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            e.utf8_error(),
        ))
    })
}

fn refused(path: &Path, why: &str) -> anyhow::Error {
    LibrarianRecoverableError::with_hint(
        format!("refusing to read `{}`: {why}", path.display()),
        "Nothing was read. The librarian reads a file only where it would write it, inside the \
         repository its path belongs to, and never a location on the read deny-list. If the path \
         is a symbolic link out of the repository, read the target under its own path with your \
         file tools, or replace the link with a regular file.",
    )
}

/// An OS error from `std::fs` names no file ("No such file or directory (os error 2)"). This keeps
/// the kind, so callers can still branch on `NotFound`, and puts the path in the text.
fn io_at(path: &Path) -> impl Fn(std::io::Error) -> ReadError + '_ {
    move |e| {
        ReadError::Io(std::io::Error::new(
            e.kind(),
            format!("{}: {e}", path.display()),
        ))
    }
}

/// Open once, check the opened file, judge the canonical path, tie the two together, read from
/// the descriptor. `judge` sees the canonical path and decides.
fn read_verified(
    path: &Path,
    judge: impl Fn(&Path) -> anyhow::Result<()>,
) -> Result<Vec<u8>, ReadError> {
    use std::io::Read;
    // Before opening: opening a FIFO blocks and a device never ends, so a non-regular target is
    // refused without an open. The opened handle is checked again below.
    let pre = std::fs::metadata(path).map_err(io_at(path))?;
    if !pre.is_file() {
        return Err(ReadError::Refused(refused(
            path,
            "it is not a regular file",
        )));
    }
    let mut file = open_for_read(path).map_err(io_at(path))?;
    let opened = file.metadata().map_err(io_at(path))?;
    if !opened.is_file() {
        return Err(ReadError::Refused(refused(
            path,
            "it is not a regular file",
        )));
    }
    #[cfg(test)]
    tests::between_open_and_check(path);
    // The path judged is the DESCRIPTOR's own where the kernel can name it (Linux): the opened
    // file's real location, whatever the spelling's links do after the open. Elsewhere the
    // spelling is canonicalized and tied back to the opened inode below.
    let real = match descriptor_path(&file) {
        Some(p) => p,
        None => std::fs::canonicalize(path).map_err(|_| changed(path))?,
    };
    judge(&real).map_err(ReadError::Refused)?;
    #[cfg(test)]
    tests::after_judge(path);
    same_file(&opened, &real).map_err(|_| changed(path))?;
    // Fallible, as `std::fs::read` is: a file too large to hold (a sparse file can claim any
    // size) is an error, never an allocation failure that aborts the process.
    let mut buf = Vec::new();
    let len = usize::try_from(opened.len()).unwrap_or(usize::MAX);
    buf.try_reserve_exact(len).map_err(|e| {
        ReadError::Io(std::io::Error::new(
            std::io::ErrorKind::OutOfMemory,
            format!(
                "the file is too large to read ({} bytes): {e}",
                opened.len()
            ),
        ))
    })?;
    file.read_to_end(&mut buf).map_err(io_at(path))?;
    Ok(buf)
}

fn changed(path: &Path) -> ReadError {
    ReadError::Refused(refused(
        path,
        "it changed while it was being opened (a link was replaced between the open and the \
         check)",
    ))
}

/// `O_NONBLOCK` so a FIFO swapped in after the `metadata` check cannot block the open; it has no
/// effect on reading a regular file.
#[cfg(unix)]
fn open_for_read(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
}

#[cfg(not(unix))]
fn open_for_read(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::File::open(path)
}

/// The path the kernel records for an open descriptor (`/proc/self/fd/N`), or `None` where it
/// cannot say (no `/proc`, a non-path descriptor, another OS).
#[cfg(target_os = "linux")]
fn descriptor_path(file: &std::fs::File) -> Option<PathBuf> {
    use std::os::fd::AsRawFd;
    #[cfg(test)]
    if tests::fd_path_disabled() {
        return None;
    }
    let p = std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).ok()?;
    p.is_absolute().then_some(p)
}

/// macOS (`F_GETPATH`) and the other platforms are not wired: the canonicalized spelling is
/// judged and tied to the opened inode by `same_file`, which a swap of a PARENT directory between
/// the check and the inode comparison can still defeat (unverified, stated in the module doc).
#[cfg(not(target_os = "linux"))]
fn descriptor_path(_file: &std::fs::File) -> Option<PathBuf> {
    None
}

/// Does `real` still name the inode that was opened? `real` is canonical, so it is never a link:
/// its OWN inode is compared (`symlink_metadata`). Following a link here (`metadata`) let a leaf
/// swapped to an inside file for the judgement and back to the outward link for this check pass
/// (review round 1, F2).
#[cfg(unix)]
pub(crate) fn same_file(opened: &std::fs::Metadata, real: &Path) -> anyhow::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let now = std::fs::symlink_metadata(real)?;
    if (now.dev(), now.ino()) != (opened.dev(), opened.ino()) {
        anyhow::bail!("not the opened file");
    }
    Ok(())
}

/// Windows: `std` has no stable file index, so nothing ties the judged path to the opened file and
/// the judge-then-read window stays open. Unverified (decision D9).
#[cfg(not(unix))]
pub(crate) fn same_file(_opened: &std::fs::Metadata, _real: &Path) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Not `#[cfg(unix)]`: the missing-file and invalid-UTF-8 tests below run on every platform and
    // call it. A unix-only helper broke the Windows lib-test build (CI run 41450758460).
    fn canon(p: &Path) -> PathBuf {
        std::fs::canonicalize(p).unwrap()
    }
    /// A test's action between the door's open and its check (`read_verified`).
    type Hook = Box<dyn Fn(&Path)>;

    std::thread_local! {
        /// A test's action between the door's open and its check (`read_verified`): the window a
        /// concurrent link swap would use.
        static BETWEEN: std::cell::RefCell<Option<Hook>> =
            const { std::cell::RefCell::new(None) };
    }

    pub(super) fn between_open_and_check(path: &Path) {
        BETWEEN.with(|h| {
            if let Some(f) = h.borrow().as_ref() {
                f(path)
            }
        });
    }

    std::thread_local! {
        /// A test's action between the judgement and the inode check: the window for a swap
        /// BACK, after the judge was shown an inside path.
        static AFTER_JUDGE: std::cell::RefCell<Option<Hook>> =
            const { std::cell::RefCell::new(None) };
        /// Pretend the platform cannot name an open descriptor's path, so the fallback (canonicalize
        /// then compare inodes) is the one under test.
        static NO_FD_PATH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    pub(super) fn after_judge(path: &Path) {
        AFTER_JUDGE.with(|h| {
            if let Some(f) = h.borrow().as_ref() {
                f(path)
            }
        });
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub(super) fn fd_path_disabled() -> bool {
        NO_FD_PATH.with(|c| c.get())
    }

    #[cfg(unix)]
    fn set_hooks(between: Option<Hook>, after: Option<Hook>) {
        BETWEEN.with(|h| *h.borrow_mut() = between);
        AFTER_JUDGE.with(|h| *h.borrow_mut() = after);
    }

    /// A repository, an outside directory holding `key.md` (the secret), and `root/notes.md`.
    #[cfg(unix)]
    fn flip_flop_fixture() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let base = canon(t.path());
        let root = base.join("repo");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(base.join("out")).unwrap();
        std::fs::write(base.join("out/key.md"), "FAKE-KEY-MARKER").unwrap();
        let outside = base.join("out/key.md");
        (t, root, outside, base)
    }

    #[cfg(unix)]
    fn assert_refused_without_the_secret(got: Result<Vec<u8>, ReadError>, what: &str) {
        match got {
            Err(ReadError::Refused(_)) => {}
            Ok(b) => panic!(
                "{what}: the door returned {:?}, the bytes of the file it opened, after judging \
                 another",
                String::from_utf8_lossy(&b)
            ),
            Err(other) => panic!("{what}: expected a refusal, got {other:?}"),
        }
    }

    /// Review round 1, F2: open while the leaf links OUTSIDE (the descriptor holds the outside
    /// inode); swap the leaf to an inside regular file, so the judged canonical path is inside and
    /// admitted; swap it BACK to the outward link before the inode check. A check that follows
    /// links (`metadata`) then finds the outside inode again and admits the bytes it opened.
    #[cfg(unix)]
    fn leaf_flip_flop(no_fd_path: bool) -> Result<Vec<u8>, ReadError> {
        let (_t, root, outside, _base) = flip_flop_fixture();
        let link = root.join("notes.md");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        let o2 = outside.clone();
        set_hooks(
            Some(Box::new(|p: &Path| {
                std::fs::remove_file(p).unwrap();
                std::fs::write(p, "inside").unwrap();
            })),
            Some(Box::new(move |p: &Path| {
                std::fs::remove_file(p).unwrap();
                std::os::unix::fs::symlink(&o2, p).unwrap();
            })),
        );
        NO_FD_PATH.with(|c| c.set(no_fd_path));
        let got = ReadDoor::new(vec![root.clone()]).bytes(&link);
        NO_FD_PATH.with(|c| c.set(false));
        set_hooks(None, None);
        got
    }

    #[cfg(unix)]
    #[test]
    fn a_leaf_swapped_inside_for_the_judgement_and_back_is_refused() {
        assert_refused_without_the_secret(leaf_flip_flop(false), "descriptor path");
    }

    /// The same flip-flop where the platform cannot name an open descriptor's path: the fallback
    /// compares the opened inode with the canonical path's OWN inode (`symlink_metadata`), and a
    /// link there is never the opened file.
    #[cfg(unix)]
    #[test]
    fn a_leaf_swapped_inside_and_back_is_refused_by_the_fallback_too() {
        assert_refused_without_the_secret(leaf_flip_flop(true), "fallback");
    }

    /// The parent-directory form of the flip-flop, which an inode check on the canonical path
    /// cannot catch even with `symlink_metadata` (the leaf itself is never a link): the spelling
    /// is `root/d/key.md`; `d` is a link to the outside directory when the door opens; a real
    /// directory holding an inside `key.md` when it canonicalizes and judges; the outward link
    /// again at the inode check, so `root/d/key.md` resolves through it to the opened inode. On
    /// Linux the door judges the DESCRIPTOR's own path (`/proc/self/fd`), which is the opened
    /// file's real location whatever the spelling does afterwards.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_parent_directory_swapped_inside_for_the_judgement_and_back_is_refused() {
        let (_t, root, _outside, base) = flip_flop_fixture();
        let d = root.join("d");
        std::os::unix::fs::symlink(base.join("out"), &d).unwrap();
        let out = base.join("out");
        let (d1, d2) = (d.clone(), d.clone());
        let o2 = out.clone();
        set_hooks(
            Some(Box::new(move |_p: &Path| {
                std::fs::remove_file(&d1).unwrap();
                std::fs::create_dir(&d1).unwrap();
                std::fs::write(d1.join("key.md"), "inside").unwrap();
            })),
            Some(Box::new(move |_p: &Path| {
                std::fs::remove_dir_all(&d2).unwrap();
                std::os::unix::fs::symlink(&o2, &d2).unwrap();
            })),
        );
        let got = ReadDoor::new(vec![root.clone()]).bytes(&d.join("key.md"));
        set_hooks(None, None);
        assert_refused_without_the_secret(got, "parent flip-flop");
    }

    /// Review round 1, F4: a refusal names the SPELLING and the repository root, never the
    /// resolved location outside it (which would tell the caller that the target exists and
    /// where).
    #[cfg(unix)]
    #[test]
    fn a_refusal_names_the_spelling_and_the_root_never_the_outside_target() {
        let (_t, root, outside, _base) = flip_flop_fixture();
        std::fs::rename(&outside, outside.with_file_name("secret-place-id_rsa")).unwrap();
        let target = outside.with_file_name("secret-place-id_rsa");
        let link = root.join("n.md");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let door = ReadDoor::new(vec![root.clone()]);
        let texts = [
            door.text(&link).unwrap_err().to_string(),
            format!("{:#}", door.refusal(&link).unwrap()),
            format!("{:#}", ReadDoor::new(Vec::new()).refusal(&link).unwrap()),
        ];
        // The no-root branch needs a spelling no repository contains: the same link, outside it.
        let bare = _base.join("bare");
        std::fs::create_dir_all(&bare).unwrap();
        std::os::unix::fs::symlink(&target, bare.join("n.md")).unwrap();
        let no_root = format!(
            "{:#}",
            ReadDoor::new(Vec::new())
                .refusal(&bare.join("n.md"))
                .unwrap()
        );
        assert!(
            no_root.contains("no managed root"),
            "the no-root branch: {no_root}"
        );
        let texts = [
            texts[0].clone(),
            texts[1].clone(),
            texts[2].clone(),
            no_root,
        ];
        for t in &texts {
            assert!(t.contains("n.md"), "the spelling is named: {t}");
            assert!(
                !t.contains("secret-place"),
                "the outside target must not be named: {t}"
            );
        }
    }

    /// Review round 1, F3: a sparse file larger than any allocation. `std::fs::read`, which the
    /// walk used before the door, returns an error; `Vec::with_capacity` aborts the process. Run
    /// in a child process so an abort is a failed assertion rather than a dead test harness.
    #[cfg(unix)]
    #[test]
    fn a_file_too_large_to_hold_is_an_error_not_an_abort() {
        let t = tempfile::tempdir().unwrap();
        let root = canon(t.path()).join("repo");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let f = std::fs::File::create(root.join("big.md")).unwrap();
        if let Err(e) = f.set_len(1u64 << 62) {
            eprintln!("SKIPPED: this filesystem cannot hold a sparse 4 EiB file ({e})");
            return;
        }
        drop(f);
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "librarian::read_door::tests::huge_file_child",
                "--ignored",
                "--nocapture",
            ])
            .env("CS_HUGE_FILE", root.join("big.md"))
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && stdout.contains("HUGE-CHILD-RAN io-error"),
            "the door must return an error for an unallocatable file, the child said: {:?}\n{stdout}\n{}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[cfg(unix)]
    #[test]
    #[ignore = "child of a_file_too_large_to_hold_is_an_error_not_an_abort"]
    fn huge_file_child() {
        let p = PathBuf::from(std::env::var("CS_HUGE_FILE").expect("run by the parent"));
        let root = p.parent().unwrap().to_path_buf();
        match ReadDoor::new(vec![root]).bytes(&p) {
            Err(ReadError::Io(_)) => println!("HUGE-CHILD-RAN io-error"),
            other => println!(
                "HUGE-CHILD-RAN unexpected {:?}",
                other.map(|v| v.len()).map_err(|e| e.to_string())
            ),
        }
    }

    /// The race the inode check exists for, made deterministic: the door opens a link that points
    /// OUTSIDE (the descriptor now holds the outside file), the link is then re-pointed at a file
    /// INSIDE, so the canonical path the door judges is inside and admitted. Only the inode check
    /// sees that the judged path is not the opened file; without it the outside bytes come back.
    #[cfg(unix)]
    #[test]
    fn a_link_swapped_between_the_open_and_the_check_is_refused() {
        let t = tempfile::tempdir().unwrap();
        let base = canon(t.path());
        let root = base.join("repo");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(base.join("out")).unwrap();
        std::fs::write(root.join("real.md"), "inside").unwrap();
        std::fs::write(base.join("out/key.md"), "FAKE-KEY-MARKER").unwrap();
        let link = root.join("notes.md");
        std::os::unix::fs::symlink(base.join("out/key.md"), &link).unwrap();
        let real = root.join("real.md");
        BETWEEN.with(|h| {
            *h.borrow_mut() = Some(Box::new(move |p: &Path| {
                std::fs::remove_file(p).unwrap();
                std::os::unix::fs::symlink(&real, p).unwrap();
            }))
        });
        let got = ReadDoor::new(vec![root.clone()]).bytes(&link);
        BETWEEN.with(|h| *h.borrow_mut() = None);
        match got {
            // Refused by the judgement of the descriptor's path (Linux) or by the inode check.
            Err(ReadError::Refused(_)) => {}
            Ok(b) => panic!(
                "the door returned {} bytes of the file it opened, judged on another",
                b.len()
            ),
            Err(other) => panic!("expected a refusal, got {other:?}"),
        }
        // Control: with nothing swapped, the in-repo file reads.
        assert_eq!(
            ReadDoor::new(vec![root.clone()])
                .text(&root.join("real.md"))
                .unwrap(),
            "inside"
        );
    }

    /// The inode check, through its seam: the opened file's metadata against a path that names a
    /// DIFFERENT file is refused, and against the same file is admitted. This is the step that
    /// closes the race between the check and the read; without it a link swapped after the open
    /// would be judged on one file while another is read.
    #[cfg(unix)]
    #[test]
    fn the_door_refuses_a_path_that_no_longer_names_the_opened_file() {
        let t = tempfile::tempdir().unwrap();
        let a = t.path().join("a.md");
        let b = t.path().join("b.md");
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        let opened = std::fs::File::open(&a).unwrap().metadata().unwrap();
        assert!(
            same_file(&opened, &a).is_ok(),
            "control: the same file is admitted"
        );
        assert!(
            same_file(&opened, &b).is_err(),
            "a path naming another inode is refused"
        );
    }

    /// Opening a FIFO blocks and a device never ends, so a target that is not a regular file is
    /// refused before it is opened; a directory (and a link to one) too.
    #[cfg(unix)]
    #[test]
    fn a_target_that_is_not_a_regular_file_is_refused_without_opening_it() {
        let t = tempfile::tempdir().unwrap();
        let root = canon(t.path());
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("dir")).unwrap();
        std::os::unix::fs::symlink(root.join("dir"), root.join("todir.md")).unwrap();
        let fifo = root.join("pipe.md");
        let c = std::ffi::CString::new(fifo.to_string_lossy().as_bytes()).unwrap();
        // SAFETY: a plain mkfifo(3) call on a NUL-terminated path in a test's own temp dir.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        let door = ReadDoor::new(vec![root.clone()]);
        for p in [root.join("dir"), root.join("todir.md"), fifo] {
            match door.bytes(&p) {
                Err(ReadError::Refused(e)) => {
                    assert!(format!("{e:#}").contains("not a regular file"), "{e:#}")
                }
                other => panic!("{} must be refused, got {other:?}", p.display()),
            }
        }
    }

    /// With no managed root and no repository to name, there is nothing to judge a link against:
    /// the door reads only a spelling that crosses no link, leaf OR parent. (The write door judges
    /// only the leaf there, so this is the one place the read door is the stricter.)
    #[cfg(unix)]
    #[test]
    fn with_no_root_to_name_a_spelling_through_any_link_is_refused() {
        let t = tempfile::tempdir().unwrap();
        let base = canon(t.path());
        let p = base.join("p");
        let out = base.join("out");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("x.md"), "outside").unwrap();
        std::fs::write(p.join("plain.md"), "plain").unwrap();
        std::fs::write(p.join("real.md"), "real").unwrap();
        std::os::unix::fs::symlink(out.join("x.md"), p.join("leaf.md")).unwrap();
        std::os::unix::fs::symlink("real.md", p.join("inleaf.md")).unwrap();
        std::os::unix::fs::symlink(&out, p.join("dirlink")).unwrap();
        let door = ReadDoor::new(Vec::new());
        assert_eq!(door.text(&p.join("plain.md")).unwrap(), "plain");
        for refused in ["leaf.md", "inleaf.md", "dirlink/x.md"] {
            assert!(
                matches!(door.text(&p.join(refused)), Err(ReadError::Refused(_))),
                "{refused}"
            );
            assert!(door.refusal(&p.join(refused)).is_some(), "{refused}");
        }
    }

    /// The predicate for stored bytes: a dangling leaf link is refused (where it pointed cannot be
    /// judged); a missing PLAIN path is judged where it would be, and admitted inside its root.
    #[cfg(unix)]
    #[test]
    fn the_predicate_refuses_a_dangling_link_and_judges_a_missing_plain_path() {
        let t = tempfile::tempdir().unwrap();
        let root = canon(t.path());
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::os::unix::fs::symlink(root.join("gone.md"), root.join("dangling.md")).unwrap();
        let door = ReadDoor::new(vec![root.clone()]);
        assert!(door.refusal(&root.join("dangling.md")).is_some());
        assert!(door.refusal(&root.join("never-existed.md")).is_none());
    }
    /// A row whose file is gone (a removed worktree, a move outside the librarian) answered the
    /// bare operating-system text, "No such file or directory (os error 2)": no path, so the
    /// caller could not tell which row was stale. The error keeps its kind (callers branch on
    /// `NotFound`) and now names the path.
    #[test]
    fn a_missing_file_is_an_io_error_that_names_its_path() {
        let t = tempfile::tempdir().unwrap();
        let root = canon(t.path());
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let gone = root.join("worktree-removed").join("bug.md");
        let door = ReadDoor::new(vec![root.clone()]);
        match door.text(&gone) {
            Err(ReadError::Io(e)) => {
                assert_eq!(e.kind(), std::io::ErrorKind::NotFound);
                assert!(e.to_string().contains(&gone.display().to_string()), "{e}");
            }
            other => panic!("a missing file must be an Io error, got {other:?}"),
        }
        let shown = door.text(&gone).unwrap_err().to_string();
        assert!(shown.contains(&gone.display().to_string()), "{shown}");
    }

    /// At the tool boundary a missing file is an expected, input-driven failure (the caller holds
    /// an id whose row is stale), so it is recoverable and says what to do next. It was a hard
    /// error with the bare OS text.
    #[test]
    fn a_missing_file_reaches_the_tool_boundary_as_a_recoverable_error_with_a_way_on() {
        let t = tempfile::tempdir().unwrap();
        let root = canon(t.path());
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let gone = root.join("gone.md");
        let err = ReadDoor::new(vec![root.clone()])
            .text(&gone)
            .unwrap_err()
            .into_anyhow();
        let rec = err
            .downcast_ref::<LibrarianRecoverableError>()
            .unwrap_or_else(|| panic!("must stay recoverable, got {err:#}"));
        assert!(rec.message.contains(&gone.display().to_string()), "{rec}");
        let hint = rec.hint.as_deref().expect("a hint says what to do next");
        assert!(
            hint.contains("rel_path"),
            "the hint names the way on: {hint}"
        );
    }

    /// Other OS failures are not turned into a recoverable error: they stay what they were.
    #[test]
    fn an_invalid_utf8_file_stays_a_hard_io_error() {
        let t = tempfile::tempdir().unwrap();
        let root = canon(t.path());
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let bad = root.join("bad.md");
        std::fs::write(&bad, [0xff, 0xfe, 0xfd]).unwrap();
        let err = ReadDoor::new(vec![root.clone()])
            .text(&bad)
            .unwrap_err()
            .into_anyhow();
        assert!(err.downcast_ref::<LibrarianRecoverableError>().is_none());
    }

    /// The precondition ~250 other tests silently assume: the temp dir is spelled WITHOUT a symbolic
    /// link. `tempfile::tempdir()` lives under `std::env::temp_dir()`, which is `$TMPDIR`. On macOS
    /// that is `/var/folders/…/T`, and `/var` is a link to `/private/var`, so every fixture is spelled
    /// through a link, and this door (which, with no managed root to name, refuses any spelling that
    /// crosses one) refuses to read it. macOS CI lost 243 of its 263 lib-test failures to that, and a
    /// further test to the `/private/var` respelling; on Linux the same failures reproduce with
    /// `TMPDIR` pointing at a symlink. This test fails FIRST and says why, instead of 250 tests
    /// failing with messages that read as door bugs.
    #[cfg(unix)]
    #[test]
    fn the_temp_dir_is_spelled_without_a_symbolic_link() {
        let spelled: PathBuf = std::env::temp_dir().components().collect();
        let real = std::fs::canonicalize(&spelled).expect("the temp dir must exist");
        assert_eq!(
            spelled, real,
            "the temp dir is spelled through a symbolic link ({spelled:?} is really {real:?}), so \
         every fixture made with tempfile is too, and the read door refuses them. Point TMPDIR \
         at the real path: export TMPDIR=\"$(cd \"${{TMPDIR:-/tmp}}\" && pwd -P)\" (CI does this \
         on macOS)"
        );
    }

    // ---------------------------------------------------------------------------------------
    // The source gate.
    // ---------------------------------------------------------------------------------------

    /// Reads of files NO repository names, each with the reason it is not a door read. An entry
    /// names the file, a fragment unique to the line, and how many raw reads such lines hold; the
    /// gate requires exactly that many (a liveness floor: an entry whose read is gone fails too,
    /// and a second read added to an allowed line is one too many).
    const ALLOWED: &[(&str, &str, usize, &str)] = &[
        (
            "workspace.rs",
            "std::fs::read_to_string(path).with_context",
            1,
            "the operator's global ~/.config/librarian/workspace.toml (or LIBRARIAN_WORKSPACE)",
        ),
        (
            "workspace.rs",
            "std::fs::OpenOptions::new()",
            1,
            "creates the default global config with create_new; opens for writing only",
        ),
        (
            "session_registry.rs",
            "/proc/{pid}/stat",
            1,
            "the kernel's process table",
        ),
        (
            "session_registry.rs",
            "std::fs::read_to_string(&path)",
            1,
            "session JSON files under the Claude profile directories, machine state",
        ),
        ("catalog/audit/host.rs", "/etc/hostname", 1, "the host name"),
        (
            "tools/context_derived_tests.rs",
            "std::fs::read_to_string(root.join(rel))",
            1,
            "a test helper reads a fixture file the test wrote itself into a temp directory; the \
             file is declared with `#[path]`, which the scan's `#[cfg(test)] mod x;` pass does not \
             follow, so it is scanned as production",
        ),        (
            "catalog/audit/shard.rs",
            "std::fs::OpenOptions::new()",
            1,
            "the export's append-mode open of a shard (write side; `.read(true)` is only for the \
             Windows lock, no content is read); writing through a committed link is tracked in \
             docs/issues/2026-10-17-doc-update-writes-through-a-catalogued-symlink-and-rewrites-a-file-outside-the-root.md",
        ),
        (
            "catalog/audit/shard.rs",
            "std::fs::File::open(&dir)",
            1,
            "audit shard I/O is out of this fix's scope: an fsync of a directory, no content",
        ),
        (
            "tools/create.rs",
            "std::fs::OpenOptions::new()",
            1,
            "the exclusive create of a new artifact's file (write side, create_new; no content is \
             read)",
        ),
        (
            "derived/seed.rs",
            "std::fs::OpenOptions::new()",
            1,
            "the exclusive create of a seed's temporary copy beside the derived index (write side, \
             create_new; SQLite writes the copy, no content is read)",
        ),
        (
            "derived/seed.rs",
            "std::fs::File::open(dir)",
            1,
            "an fsync of the worktree's .codescout directory after the seed is linked; no content",
        ),
    ];

    /// Production code of a Rust source: every `#[cfg(test)]` item blanked, and every string,
    /// character literal and comment blanked, so a pattern is matched on CODE only and line
    /// numbers survive. Returns the blanked text and the names of `#[cfg(test)] mod x;`
    /// declarations (whose files are test code in full).
    fn production_code(src: &str) -> (String, Vec<String>) {
        let b: Vec<char> = src.chars().collect();
        let mut code: Vec<char> = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            let c = b[i];
            let next = b.get(i + 1).copied();
            if c == '/' && next == Some('/') {
                while i < b.len() && b[i] != '\n' {
                    code.push(' ');
                    i += 1;
                }
            } else if c == '/' && next == Some('*') {
                let mut depth = 0usize;
                loop {
                    if i >= b.len() {
                        break;
                    }
                    if b[i] == '/' && b.get(i + 1) == Some(&'*') {
                        depth += 1;
                        code.extend([' ', ' ']);
                        i += 2;
                    } else if b[i] == '*' && b.get(i + 1) == Some(&'/') {
                        depth -= 1;
                        code.extend([' ', ' ']);
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        code.push(if b[i] == '\n' { '\n' } else { ' ' });
                        i += 1;
                    }
                }
            } else if c == 'r'
                && (next == Some('"') || next == Some('#'))
                && (i == 0
                    || !(b[i - 1].is_alphanumeric() || b[i - 1] == '_')
                    || (b[i - 1] == 'b'
                        && !(i > 1 && (b[i - 2].is_alphanumeric() || b[i - 2] == '_'))))
            {
                // A raw string: r"..." or r#"..."#, or a raw BYTE string (br"..." / br#"..."#),
                // whose leading `b` is an ident character the plain test would stop at.
                let mut j = i + 1;
                let mut hashes = 0;
                while j < b.len() && b[j] == '#' {
                    hashes += 1;
                    j += 1;
                }
                if j < b.len() && b[j] == '"' {
                    code.push('r');
                    code.extend(std::iter::repeat_n(' ', j - i));
                    i = j + 1;
                    'raw: while i < b.len() {
                        if b[i] == '"' && (1..=hashes).all(|k| b.get(i + k) == Some(&'#')) {
                            code.extend(std::iter::repeat_n(' ', hashes + 1));
                            i += hashes + 1;
                            break 'raw;
                        }
                        code.push(if b[i] == '\n' { '\n' } else { ' ' });
                        i += 1;
                    }
                } else if hashes == 1 && b.get(j).is_some_and(|ch| ch.is_alphabetic() || *ch == '_')
                {
                    // A raw IDENTIFIER (`r#read`): the identifier itself, as code, so a path
                    // spelled with one (`std::fs::r#read`) reads as the path it is (round 3, R3-9).
                    code.extend([' ', ' ']);
                    i += 2;
                } else {
                    code.push(c);
                    i += 1;
                }
            } else if c == '"' {
                code.push(' ');
                i += 1;
                while i < b.len() && b[i] != '"' {
                    if b[i] == '\\' {
                        code.push(' ');
                        i += 1;
                    }
                    if i < b.len() {
                        code.push(if b[i] == '\n' { '\n' } else { ' ' });
                        i += 1;
                    }
                }
                code.push(' ');
                i += 1;
            } else if c == '\'' {
                // A char literal ('x', '\n', '\'') or a lifetime ('a): a char literal closes
                // within a few characters, a lifetime does not.
                if next == Some('\\') {
                    let mut j = i + 2;
                    while j < b.len() && b[j] != '\'' {
                        j += 1;
                    }
                    code.extend(std::iter::repeat_n(' ', j.min(b.len() - 1) + 1 - i));
                    i = j + 1;
                } else if b.get(i + 2) == Some(&'\'') {
                    code.extend([' ', ' ', ' ']);
                    i += 3;
                } else {
                    code.push(c);
                    i += 1;
                }
            } else {
                code.push(c);
                i += 1;
            }
        }
        let code: String = code.into_iter().collect();
        // Blank every `#[cfg(test)]` item: up to its `;` or through its braced body.
        let mut out: Vec<char> = code.chars().collect();
        let mut test_mods = Vec::new();
        let needle: Vec<char> = "#[cfg(test)]".chars().collect();
        let mut i = 0;
        while i + needle.len() <= out.len() {
            if out[i..i + needle.len()] != needle[..] {
                i += 1;
                continue;
            }
            let start = i;
            let mut j = i + needle.len();
            let mut end = None;
            // An item ends at its `;` or its braced body; an attributed match ARM, struct-literal
            // FIELD or list element ends at its `,`, or just before the bracket that closes the
            // list it is the last element of. Without the `,` and the closing-bracket cases the
            // blank ran on to the next `}` and swallowed the next, production, arm or field
            // (review round 3, R3-9). Commas inside `()`, `[]`, `{}` or generics `<>` are not
            // the item's end.
            let mut depth = 0usize;
            let mut paren = 0usize;
            let mut angle = 0usize;
            let mut header = String::new();
            while j < out.len() {
                let prev = out[j - 1];
                match out[j] {
                    ';' if depth == 0 && paren == 0 => {
                        end = Some(j);
                        break;
                    }
                    ',' if depth == 0 && paren == 0 && angle == 0 => {
                        end = Some(j);
                        break;
                    }
                    '(' | '[' => paren += 1,
                    ')' | ']' if paren == 0 && depth == 0 => {
                        end = Some(j - 1);
                        break;
                    }
                    ')' | ']' => paren = paren.saturating_sub(1),
                    // `<` opens generics only where rustfmt'ed code writes them: right after
                    // an identifier or `::`, with no space after (`Vec<u8>`, `f::<A, B>`).
                    // A comparison or a shift is spaced (`x < 3`, `x <= 3`, `1 << 2`) and
                    // must not keep the item open past its own comma (round 4, R4-4).
                    '<' if depth == 0
                        && paren == 0
                        && (prev.is_alphanumeric() || prev == '_' || prev == ':')
                        && out
                            .get(j + 1)
                            .is_some_and(|n| !n.is_whitespace() && *n != '=' && *n != '<') =>
                    {
                        angle += 1
                    }
                    '>' if depth == 0 && paren == 0 && prev != '=' && prev != '-' => {
                        angle = angle.saturating_sub(1)
                    }
                    '{' => depth += 1,
                    '}' if depth == 0 => {
                        end = Some(j - 1);
                        break;
                    }
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(j);
                            break;
                        }
                    }
                    ch => {
                        if depth == 0 {
                            header.push(ch);
                        }
                    }
                }
                j += 1;
            }
            let end = end.expect("a #[cfg(test)] item ends");
            let words: Vec<&str> = header.split_whitespace().collect();
            if out[end] == ';' {
                if let Some(pos) = words.iter().position(|w| *w == "mod") {
                    if let Some(name) = words.get(pos + 1) {
                        test_mods.push(name.to_string());
                    }
                }
            }
            for ch in &mut out[start..=end] {
                if *ch != '\n' {
                    *ch = ' ';
                }
            }
            i = end + 1;
        }
        (out.into_iter().collect(), test_mods)
    }

    /// Tokens of LEXED code (strings and comments already blanked), each with its 0-based line:
    /// identifiers, `::` as one token, and every other non-space character on its own. Whitespace
    /// separates nothing that matters, so `File :: open` and `read_to_string\n(p)` read as their
    /// tight spellings do.
    fn tokens(code: &str) -> Vec<(usize, String)> {
        let b: Vec<char> = code.chars().collect();
        let mut out = Vec::new();
        let (mut i, mut line) = (0, 0);
        while i < b.len() {
            let c = b[i];
            if c == '\n' {
                line += 1;
                i += 1;
            } else if c.is_whitespace() {
                i += 1;
            } else if c.is_ascii_alphanumeric() || c == '_' {
                let start = i;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == '_') {
                    i += 1;
                }
                out.push((line, b[start..i].iter().collect()));
            } else if c == ':' && b.get(i + 1) == Some(&':') {
                out.push((line, "::".to_string()));
                i += 2;
            } else {
                out.push((line, c.to_string()));
                i += 1;
            }
        }
        out
    }

    /// Does a path expression (its identifier segments, in order) name a content read? Judged on
    /// the PATH, whatever follows it (a call, a turbofish, nothing at all when it is passed as a
    /// function value): `fs::read`, `fs::read_to_string`, `fs::OpenOptions`, `File::open`,
    /// `File::options`, `OpenOptions::new`, `io::read_to_string`, `tokio::fs`. Naming `fs::File`
    /// alone is not a read (`File::create` is a write); its `open`/`options` are.
    fn path_reads(segs: &[&str]) -> bool {
        segs.windows(2).any(|w| {
            matches!(
                (w[0], w[1]),
                ("fs", "read" | "read_to_string" | "OpenOptions")
                    | ("File", "open" | "options")
                    | ("OpenOptions", "new")
                    | ("io", "read_to_string")
                    | ("tokio", "fs")
            )
        })
    }

    /// Raw content reads per line of LEXED production code (`production_code`): how many each line
    /// holds. The one definition of "a raw read" the gate counts. A PATH expression (identifiers
    /// joined by `::`, a qualified `<T>::` included) that names a read counts once on its line, so
    /// `std::fs::File::open` is one read; a `use` item counts once on the line it starts when it
    /// imports a reading function or type or aliases the module (fail closed on `*` and `as`).
    fn read_counts(code: &str) -> Vec<usize> {
        let mut counts = vec![0usize; code.lines().count().max(1)];
        let toks = tokens(code);
        let is_ident = |t: &str| t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        let mut i = 0;
        while i < toks.len() {
            let (line, t) = (&toks[i].0, toks[i].1.as_str());
            if t == "use" {
                let end = toks[i..]
                    .iter()
                    .position(|(_, t)| t == ";")
                    .map_or(toks.len(), |e| i + e);
                let item: Vec<&str> = toks[i + 1..end].iter().map(|(_, t)| t.as_str()).collect();
                if use_item_reads(&item) {
                    counts[*line] += 1;
                }
                i = end + 1;
                continue;
            }
            if !is_ident(t) {
                i += 1;
                continue;
            }
            let mut segs = vec![t];
            let mut j = i + 1;
            loop {
                let at = |k: usize| toks.get(k).map(|(_, t)| t.as_str());
                match (at(j), at(j + 1), at(j + 2)) {
                    (Some("::"), Some(n), _) if is_ident(n) => {
                        segs.push(n);
                        j += 2;
                    }
                    (Some(">"), Some("::"), Some(n)) if is_ident(n) => {
                        segs.push(n);
                        j += 3;
                    }
                    _ => break,
                }
            }
            if path_reads(&segs) {
                counts[*line] += 1;
            }
            i = j;
        }
        counts
    }

    /// Does a `use` item (its tokens after `use`, to the `;`) import a reading function or type,
    /// or alias a reading module? Grouped root imports (`use std::{fs::File, io}`) are judged on
    /// all their names together, which over-counts rather than misses.
    fn use_item_reads(item: &[&str]) -> bool {
        let item: Vec<&str> = item.iter().copied().skip_while(|t| *t == "::").collect();
        let (root, module) = (item.first().copied(), item.get(2).copied());
        let names = &item[item.len().min(3)..];
        let any = |set: &[&str]| names.iter().any(|t| set.contains(t));
        let fs_names = ["read", "read_to_string", "File", "OpenOptions", "*", "as"];
        match (root, module) {
            (Some("tokio"), Some("fs")) => true,
            (Some("tokio"), Some("{")) => names.contains(&"fs"),
            (Some("std"), Some("{")) => any(&fs_names),
            (Some("std"), Some("fs")) => any(&fs_names),
            (Some("std"), Some("io")) => any(&["read_to_string", "*", "as"]),
            _ => false,
        }
    }

    /// Every production read of file content in `src/librarian` goes through this module. A raw
    /// read added anywhere else, or a second one in a file the allow-list names, turns this red;
    /// so does an allow-list entry whose read is gone. The door's own file is exempt, and must
    /// show its own raw open: that is the proof the scanner sees production code at all.
    #[test]
    fn no_librarian_production_read_bypasses_the_read_door() {
        let lib = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src/librarian"));
        let mut files: Vec<PathBuf> = walkdir::WalkDir::new(&lib)
            .into_iter()
            .filter_map(|e| e.ok())
            .map(|e| e.into_path())
            .filter(|p| p.extension().is_some_and(|x| x == "rs"))
            .collect();
        files.sort();
        // Pass 1: the files a `#[cfg(test)] mod x;` declares are test code in full.
        let mut test_files: std::collections::BTreeSet<PathBuf> = Default::default();
        for f in &files {
            let src = std::fs::read_to_string(f).unwrap();
            let (_, mods) = production_code(&src);
            let dir = if f.file_name().is_some_and(|n| n == "mod.rs") {
                f.parent().unwrap().to_path_buf()
            } else {
                f.with_extension("")
            };
            for m in mods {
                test_files.insert(dir.join(format!("{m}.rs")));
                test_files.insert(dir.join(&m).join("mod.rs"));
            }
        }
        let mut hits: Vec<(String, String)> = Vec::new();
        let mut door_hits = 0usize;
        for f in &files {
            if test_files.contains(f) {
                continue;
            }
            let rel = f
                .strip_prefix(&lib)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let src = std::fs::read_to_string(f).unwrap();
            let (code, _) = production_code(&src);
            // Every OCCURRENCE counts, not every line: a second raw read appended to an allowed
            // line is a second read.
            for (n, occurrences) in read_counts(&code).into_iter().enumerate() {
                if occurrences == 0 {
                    continue;
                }
                if rel == "read_door.rs" {
                    door_hits += occurrences;
                    continue;
                }
                let original = src.lines().nth(n).unwrap_or("").trim().to_string();
                for _ in 0..occurrences {
                    hits.push((rel.clone(), original.clone()));
                }
            }
        }
        assert!(
            door_hits >= 2,
            "the scanner must see the door's own open (and its non-Unix twin): {door_hits}"
        );
        let mut problems = Vec::new();
        let mut matched = vec![false; hits.len()];
        for (file, fragment, count, why) in ALLOWED {
            assert!(!why.is_empty(), "every allow-list entry carries a reason");
            let mine: Vec<usize> = hits
                .iter()
                .enumerate()
                .filter(|(_, (f, l))| f == file && l.contains(fragment))
                .map(|(i, _)| i)
                .collect();
            if mine.len() != *count {
                problems.push(format!(
                    "allow-list entry {file} `{fragment}`: expected {count} read(s), found {}",
                    mine.len()
                ));
            }
            for i in mine {
                matched[i] = true;
            }
        }
        for (i, (file, line)) in hits.iter().enumerate() {
            if !matched[i] {
                problems.push(format!(
                    "{file}: `{line}` reads a file outside the read door; route it through \
                     `read_door` (or, for a file no repository names, add it to ALLOWED with a \
                     reason)"
                ));
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    /// The gate's lexer, on the shapes that would make it lie: a raw read inside a string, a
    /// comment or a test module is NOT production code, and one in code is.
    #[test]
    fn the_gate_sees_code_and_not_strings_comments_or_test_items() {
        let src = r##"
fn prod() { let x = std::fs::read_to_string(p); }
// std::fs::read_to_string(in_a_comment)
fn s() { let s = "std::fs::read(in_a_string)"; let r = r#"File::open(raw)"#; let c = '{'; }
/* std::fs::read(block) */
#[cfg(test)]
mod tests { fn t() { let _ = std::fs::read(p); let b = '}'; } }
#[cfg(test)]
mod declared_tests;
fn after() -> &'static str { std::fs::File::open(q); "" }
"##;
        let (code, mods) = production_code(src);
        let hit: Vec<usize> = read_counts(&code)
            .into_iter()
            .enumerate()
            .filter(|(_, n)| *n > 0)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(hit, vec![1, 9], "{code}");
        assert_eq!(mods, vec!["declared_tests".to_string()]);
    }

    /// Review round 1, F5: equivalent spellings of a content read, each of which the gate must
    /// count. An import of a reading function or type is counted where it is imported (the bare
    /// call it enables cannot be told from any other function of that name), and so is every
    /// `.open(` on `File::options()`.
    #[test]
    fn the_gate_sees_every_spelling_of_a_content_read() {
        let probes = [
            "fn a() { let f = std::fs::File::options().read(true).open(p); }",
            "use std::fs::{read_to_string};",
            "use std::fs::{self, read};",
            "use std::fs::File;",
            "use std::fs::{File, OpenOptions};",
            "use std::fs::OpenOptions;",
            "use std::fs::*;",
            "fn c() { let s = std::io::read_to_string(f); }",
            "use std::io::read_to_string;",
            "use std::io::{self, read_to_string};",
            "use tokio::fs;",
            "use std::fs::{\n    read_to_string,\n};",
            "use std::{fs::read_to_string, io};",
            "use std::{fs::File, io::Read};",
            "use std::fs as f;",
        ];
        for probe in probes {
            let probe = probe.replace("\\n", "\n");
            let (code, _) = production_code(&probe);
            let n: usize = read_counts(&code).iter().sum();
            assert!(n > 0, "the gate does not count `{probe}` as a read");
        }
        // Controls: what is NOT a content read.
        for clean in [
            "use std::fs;",
            "use std::fs::{self, read_dir};",
            "use std::io::Read;",
            "use std::{fs, io::Read};",
            "use std::io::{self, Write};",
            "fn reuse() {}",
            "fn d() { std::fs::read_dir(p); std::fs::metadata(p); }",
        ] {
            let (code, _) = production_code(clean);
            let n: usize = read_counts(&code).iter().sum();
            assert_eq!(n, 0, "`{clean}` is not a content read");
        }
    }
    /// Review round 2, R2-8: spellings the pattern lists missed. Each must be counted; a sturdier
    /// lexer reads PATHS (a run of tokens joined by `::`), not call shapes.
    #[test]
    fn the_gate_counts_a_read_however_its_path_is_spelled() {
        let probes = [
            "fn a() { let v: Vec<_> = ps.iter().map(std::fs::read_to_string).collect(); }",
            "fn a2() { let v = p.map(fs::read); }",
            "fn a3() { let f = ps.map(File::open); }",
            "fn b() { let s = std::fs::read_to_string (p); }",
            "fn b2() { let s = std::fs::read_to_string\n(p); }",
            "fn c() { let s = std::fs::read::<&Path>(p); }",
            "fn c2() { let s = std::fs::read_to_string::<&Path>(p); }",
            "fn d() { let f = <std::fs::File>::open(p); }",
            "fn d2() { let f = std::fs::File :: open(p); }",
            "fn e() { let x = br#\"a\"b\"#; let y = std::fs::read(p); let z = \"\"; }",
            "fn g() { let o = std::fs::OpenOptions :: new(); }",
            "fn g2() { let o = OpenOptions::new().read(true).open(p); }",
            "fn h() { let x = b'\"'; let y = std::fs::read(p); let z = \"\"; }",
            "use std :: fs :: read;",
            // Review round 3, R3-9: raw identifiers, and a `#[cfg(test)]` arm or field that
            // must not blank the production arm or field after it.
            "fn r1() { let s = std::fs::r#read(p); }",
            "fn r2() { let s = std::fs::r#read_to_string(p); }",
            "fn r3(k: u8) -> u8 { match k {\n #[cfg(test)]\n 0 => 1,\n _ => { let _ = std::fs::read(p); 2 }\n } }",
            "fn r4() -> S { S {\n #[cfg(test)]\n probe: 0,\n body: { std::fs::read_to_string(p).unwrap() },\n } }",
            "fn r5(k: u8) -> u8 { match k {\n _ => { let _ = std::fs::read(p); 2 }\n #[cfg(test)]\n 0 => 1\n } }",
            "fn r6(#[cfg(test)] a: u8) { let s = std::fs::read(p); }",
            // Review round 4, R4-4: a comparison or a shift in the attributed item is not a
            // generic, so it must not keep the item open past its own comma.
            "fn g17(k: u8) -> u8 { match k {\n #[cfg(test)]\n x if x < 3 => 1,\n _ => { let _ = std::fs::read(p); 2 }\n } }",
            "fn g18(k: u8) -> u8 { match k {\n #[cfg(test)]\n x if x <= 3 => 1,\n _ => { let _ = std::fs::read(p); 2 }\n } }",
            "fn g19(k: u8) -> u8 { match k {\n #[cfg(test)]\n 0 => 1 << 2,\n _ => { let _ = std::fs::read(p); 2 }\n } }",
            "fn g20() -> S { S {\n #[cfg(test)]\n probe: 1 < 2,\n body: std::fs::read_to_string(p).unwrap(),\n } }",
            "fn g21() { f(\n #[cfg(test)] 1 < 2,\n std::fs::read(p),\n ); }",
            "fn g22() { let v = [\n #[cfg(test)] a < b,\n std::fs::read(p).is_ok(),\n ]; }",
        ];
        for probe in probes {
            let (code, _) = production_code(probe);
            let n: usize = read_counts(&code).iter().sum();
            assert!(n > 0, "the gate does not count `{probe}` as a read");
        }
        for clean in [
            "fn w() { std::fs::write(p, b); std::fs::File::create(p); fs::read_dir(p); }",
            "fn x() { let s = br#\"std::fs::read(p)\"#; }",
            // A `#[cfg(test)]` arm, field or element is still blanked itself.
            "fn y(k: u8) -> u8 { match k {\n #[cfg(test)]\n 0 => { std::fs::read(p); 1 },\n _ => 2,\n } }",
            "fn z() -> S { S {\n #[cfg(test)]\n probe: std::fs::read(p),\n body: 1,\n } }",
            "#[cfg(test)]\nfn t<A, B>(a: A, b: B) -> Result<()> { std::fs::read(p); Ok(()) }",
            "#[cfg(test)]\nfn u<F: Fn() -> u8, B>(f: F, b: B) { std::fs::read(p); }",
            // Generics still keep an attributed item open across their commas.
            "fn w() -> S { S {\n #[cfg(test)]\n t: f::<A, B>(std::fs::read(p)),\n p: 1,\n } }",
        ] {
            let (code, _) = production_code(clean);
            let n: usize = read_counts(&code).iter().sum();
            assert_eq!(n, 0, "`{clean}` is not a content read");
        }
        // One path expression is one read, whatever names it holds: the allow-list counts reads.
        let (code, _) = production_code("fn o() { let f = std::fs::File::open(p); }");
        assert_eq!(read_counts(&code).iter().sum::<usize>(), 1);
    }

    /// Review round 2, R2-6: the fallback path (no descriptor path: macOS's only path) through a
    /// STATIC directory link out of the repository. Judging the spelling instead of its
    /// canonical form survived every other test.
    #[cfg(unix)]
    #[test]
    fn the_fallback_refuses_a_static_directory_link_out() {
        let t = tempfile::tempdir().unwrap();
        let base = canon(t.path());
        let root = base.join("repo");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let out = base.join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("x.md"), "SECRET-FALLBACK").unwrap();
        std::os::unix::fs::symlink(&out, root.join("d")).unwrap();
        NO_FD_PATH.with(|c| c.set(true));
        let got = ReadDoor::new(vec![root.clone()]).bytes(&root.join("d/x.md"));
        NO_FD_PATH.with(|c| c.set(false));
        assert!(
            matches!(got, Err(ReadError::Refused(_))),
            "fallback admitted a directory link out: {:?}",
            got.map(|b| String::from_utf8_lossy(&b).into_owned())
        );
    }

    /// Review round 2, R2-7: one door (a doctor run, a walk) reading one spelling twice, the link
    /// re-pointed out of the repository between the reads. The verdict memo is keyed on the
    /// resolved path too, so the second read is judged afresh.
    #[cfg(unix)]
    #[test]
    fn one_door_judges_a_spelling_again_after_its_link_changes() {
        let t = tempfile::tempdir().unwrap();
        let base = canon(t.path());
        let root = base.join("repo");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("real")).unwrap();
        std::fs::create_dir_all(base.join("out")).unwrap();
        std::fs::write(root.join("real/x.md"), "inside").unwrap();
        std::fs::write(base.join("out/x.md"), "SECRET").unwrap();
        let l = root.join("x.md");
        std::os::unix::fs::symlink(root.join("real/x.md"), &l).unwrap();
        let door = ReadDoor::new(vec![root.clone()]);
        assert!(door.bytes(&l).is_ok(), "control: an in-repo link reads");
        std::fs::remove_file(&l).unwrap();
        std::os::unix::fs::symlink(base.join("out/x.md"), &l).unwrap();
        assert!(matches!(door.bytes(&l), Err(ReadError::Refused(_))));
        assert!(door.refusal(&l).is_some());
    }

    /// Each field a walk takes from the file is, alone, enough for a row to "hold file values"; a
    /// row the indexer cleared (`kind`/`status` `unknown`, everything else empty) holds none.
    #[test]
    fn any_one_file_field_is_enough_to_hold_file_values() {
        use crate::librarian::catalog::artifact::ArtifactRow;
        let cleared = ArtifactRow {
            id: "r".into(),
            abs_path: PathBuf::from("/r/x.md"),
            kind: "unknown".into(),
            status: "unknown".into(),
            title: None,
            owners: vec![],
            tags: vec![],
            topic: None,
            time_scope: None,
            source: Some("walk".into()),
            created_at: 1,
            updated_at: 2,
            file_mtime: 3,
            file_sha256: "aa".into(),
            confidence: 1.0,
        };
        assert!(
            !super::holds_file_values(&cleared),
            "a cleared row holds nothing"
        );
        type SetOne = fn(&mut ArtifactRow);
        let one_field: [(&str, SetOne); 7] = [
            ("title", |r| r.title = Some("t".into())),
            ("kind", |r| r.kind = "doc".into()),
            ("status", |r| r.status = "open".into()),
            ("owners", |r| r.owners = vec!["o".into()]),
            ("tags", |r| r.tags = vec!["t".into()]),
            ("topic", |r| r.topic = Some("t".into())),
            ("time_scope", |r| r.time_scope = Some("2026".into())),
        ];
        for (name, set) in one_field {
            let mut row = cleared.clone();
            set(&mut row);
            assert!(
                super::holds_file_values(&row),
                "`{name}` alone is a file value"
            );
        }
    }
    /// Review round 4, R4-3: only what `clear_kept_row` leaves counts as cleared by the read
    /// door; a row with no file values that a walk read (a hash, an mtime) does not.
    #[test]
    fn only_a_row_the_read_door_cleared_counts_as_cleared() {
        use crate::librarian::catalog::artifact::TestArtifactRowBuilder;
        let mut row = TestArtifactRowBuilder::new("r")
            .with_kind("unknown")
            .with_status("unknown")
            .build();
        row.file_sha256 = String::new();
        row.file_mtime = 0;
        assert!(super::cleared_by_the_read_door(&row));
        let mut read = row.clone();
        read.file_sha256 = "ab".into();
        assert!(!super::cleared_by_the_read_door(&read));
        let mut touched = row.clone();
        touched.file_mtime = 1;
        assert!(!super::cleared_by_the_read_door(&touched));
        let mut titled = row.clone();
        titled.title = Some("t".into());
        assert!(!super::cleared_by_the_read_door(&titled));
    }

    /// Review rounds 2 and 3 (R2-2, R3-6): a stored path holding U+FFFD that names no file is the
    /// lossy record of a non-UTF-8 name. The door does not refuse it at read time (that hid every
    /// ordinary file below such a name), but the reindex's removal predicate calls it risky. A real
    /// file whose name holds U+FFFD is judged as any other, and a plain missing path is neither.
    #[cfg(unix)]
    #[test]
    fn a_lossy_stored_path_is_risky_but_not_refused() {
        let t = tempfile::tempdir().unwrap();
        let root = canon(t.path()).join("repo");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let door = ReadDoor::new(vec![root.clone()]);
        let lossy = root.join("d\u{FFFD}/x.md");
        assert!(door.refusal(&lossy).is_none());
        assert!(door.stored_path_is_risky(&lossy));
        std::fs::create_dir_all(root.join("e\u{FFFD}")).unwrap();
        std::fs::write(root.join("e\u{FFFD}/x.md"), "ok").unwrap();
        assert!(door.refusal(&root.join("e\u{FFFD}/x.md")).is_none());
        assert!(!door.stored_path_is_risky(&root.join("e\u{FFFD}/x.md")));
        assert!(door.refusal(&root.join("never-existed.md")).is_none());
        assert!(!door.stored_path_is_risky(&root.join("never-existed.md")));
    }

    /// Review round 3, R3-1 and R3-7: a link at ANY component below the root makes a stored path
    /// risky when it dangles (leaf or parent directory) or resolves out; one that resolves inside the
    /// root does not.
    #[cfg(unix)]
    #[test]
    fn a_stored_path_is_risky_below_a_dangling_or_outward_link_at_any_component() {
        let t = tempfile::tempdir().unwrap();
        let base = canon(t.path());
        let root = base.join("repo");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("real")).unwrap();
        std::fs::write(root.join("real/x.md"), "ok").unwrap();
        std::fs::create_dir_all(base.join("out")).unwrap();
        let door = ReadDoor::new(vec![root.clone()]);
        // A parent directory link that dangles: the leaf below it names nothing.
        std::os::unix::fs::symlink(base.join("gone-dir"), root.join("dangling-dir")).unwrap();
        assert!(door.refusal(&root.join("dangling-dir/x.md")).is_none());
        assert!(door.stored_path_is_risky(&root.join("dangling-dir/x.md")));
        // A leaf link that dangles, inside the root.
        std::os::unix::fs::symlink(root.join("nowhere.md"), root.join("dangling.md")).unwrap();
        assert!(door.stored_path_is_risky(&root.join("dangling.md")));
        // A parent link out of the root, leaf missing.
        std::os::unix::fs::symlink(base.join("out"), root.join("out-dir")).unwrap();
        assert!(door.stored_path_is_risky(&root.join("out-dir/x.md")));
        // Links that resolve inside the root, leaf and parent: a second name, not a risk.
        std::os::unix::fs::symlink(root.join("real"), root.join("alias-dir")).unwrap();
        std::os::unix::fs::symlink(root.join("real/x.md"), root.join("alias.md")).unwrap();
        assert!(!door.stored_path_is_risky(&root.join("alias-dir/x.md")));
        assert!(!door.stored_path_is_risky(&root.join("alias.md")));
        // A plain vanished path is an ordinary vanished row.
        assert!(!door.stored_path_is_risky(&root.join("real/gone.md")));
    }
}

/// The opt-in read memo ([`ReadDoor::cache_reads`]). The proposition that matters is the
/// default: a door nobody asked to remember must keep reading the file as it is NOW, because
/// the verbs that write through it depend on that.
#[cfg(test)]
mod memo_tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, PathBuf, ReadDoor) {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let file = root.join("a.md");
        std::fs::write(&file, "one\n").unwrap();
        let door = ReadDoor::new(vec![root]);
        (dir, file, door)
    }

    #[test]
    fn a_door_that_was_not_asked_to_remember_reads_the_file_as_it_is_now() {
        let (_t, file, door) = fixture();
        assert_eq!(door.text(&file).unwrap(), "one\n");
        std::fs::write(&file, "two\n").unwrap();
        assert_eq!(
            door.text(&file).unwrap(),
            "two\n",
            "the default door must never serve a read from memory"
        );
        assert_eq!(door.remembered(), 0);
    }

    #[test]
    fn a_door_asked_to_remember_serves_the_second_read_from_memory() {
        let (_t, file, door) = fixture();
        door.cache_reads();
        assert_eq!(door.text(&file).unwrap(), "one\n");
        std::fs::write(&file, "two\n").unwrap();
        assert_eq!(
            door.text(&file).unwrap(),
            "one\n",
            "a changed file proves the second read came from the memo, not the disk"
        );
        assert_eq!(door.bytes(&file).unwrap(), b"one\n", "bytes share the memo");
        assert_eq!(door.remembered(), 1);
    }

    #[test]
    fn a_missing_file_is_not_remembered_and_is_asked_again() {
        let (_t, file, door) = fixture();
        door.cache_reads();
        let gone = file.with_file_name("gone.md");
        assert!(door.text(&gone).is_err());
        assert_eq!(door.remembered(), 0, "a failed read must leave no entry");
        std::fs::write(&gone, "back\n").unwrap();
        assert_eq!(
            door.text(&gone).unwrap(),
            "back\n",
            "a file that appears after a miss must be read, not reported missing again"
        );
    }

    #[test]
    fn turning_the_memo_on_for_one_door_leaves_another_door_alone() {
        let (_t, file, door) = fixture();
        let other = ReadDoor::new(vec![file.parent().unwrap().to_path_buf()]);
        door.cache_reads();
        door.text(&file).unwrap();
        std::fs::write(&file, "two\n").unwrap();
        assert_eq!(other.text(&file).unwrap(), "two\n");
    }
}

/// The deny list is a cost of about 270 `readlink` calls, so a door resolves it once and not
/// once per file. `doctor` judges every artifact row through one door: resolving per file made
/// 2.05 million `readlink` calls in a 7 s run.
///
/// **The mutation this must die on:** call `ReadDenyList::resolve()` inside `ReadDoor::verdict`
/// instead of reading `self.deny`. The count reads 5, not 1.
#[cfg(test)]
mod deny_list_tests {
    use super::*;

    #[test]
    fn a_door_resolves_the_deny_list_once_however_many_files_it_judges() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let door = ReadDoor::new(vec![root.clone()]);
        let before = crate::util::path_security::RESOLVES.with(|n| n.get());
        for i in 0..5 {
            let file = root.join(format!("f{i}.md"));
            std::fs::write(&file, "x\n").unwrap();
            assert_eq!(door.text(&file).unwrap(), "x\n");
        }
        let resolved = crate::util::path_security::RESOLVES.with(|n| n.get()) - before;
        assert_eq!(
            resolved, 1,
            "five distinct files judged through one door must resolve the deny list once"
        );
    }
}
