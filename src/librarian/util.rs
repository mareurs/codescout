use sha2::{Digest, Sha256};

pub fn sha_of_bytes(b: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(b);
    format!("{:x}", h.finalize())
}

/// Normalize a relative path to POSIX separators.
///
/// Unconditional backslash-to-forward-slash replacement on every platform —
/// matches `crate::util::fs::to_forward_slash`. The earlier platform-conditional
/// shape (no-op when `MAIN_SEPARATOR == '/'`) was a latent Linux bug: a `rel`
/// string containing a literal `\` byte (e.g. produced by upstream code that
/// already touched a Windows path, or in cross-platform test fixtures) would
/// pass through unchanged on Linux, breaking catalog LIKE matches.
pub fn normalize_rel_path(rel: &str) -> String {
    rel.replace('\\', "/")
}

/// Refuse a write whose TARGET PATH is itself a symbolic link, dangling or not.
///
/// **Why a refusal, not a replace and not a conditional write-through.** Every librarian writer
/// takes its path from the catalog (`row.abs_path`), from a frontmatter declaration or from
/// `base_dir.join(rel_path)` — none of them passes through `validate_write_path`, so nothing else
/// asks where the write lands. A write that follows a leaf link changes the link's target, and a
/// catalogued row can be a link: the indexer no longer catalogs a link out of the repository
/// (the read door refuses it, `read_door`), but a pulled commit can turn a catalogued file into a
/// link, and a catalog an older indexer wrote still holds such rows, so a row can name a file the
/// repository does not own.
///
/// * Replacing the link with a regular file (what `util::fs::atomic_write` does for the
///   `create_file` / `edit_*` tools) is wrong HERE: the caller asked to update a document and the
///   call would report success while the real document stayed unchanged and the user's link
///   silently became a stale copy.
/// * Writing through "only when the target is inside the root" supports a case the indexer never
///   produces: a link that resolves inside the root is skipped as a duplicate name and gets no
///   row, so such a row exists only from before that skip or after a link was re-pointed. Through
///   it, the write would also leave the TARGET's own catalog row behind its file. The target is addressable under its own id, and that is the route.
///
/// So any path that is a link is refused, naming the link and where it points. A missing path is
/// `Ok` (a create has nothing to refuse until it exists), and so is an `lstat` that fails for any
/// other reason: the write that follows will fail by itself and say why.
///
/// Limits, stated so they are not read as a guarantee. This checks the LEAF only (a link in a
/// parent directory is [`refuse_path_outside_root`]'s question, asked by
/// [`write_catalogued_file`]). The check and the write are separate steps, so a link can appear
/// between them. The outcome depends on when it appears:
///
/// * A link that is there at this check is refused. The error is recoverable and nothing is
///   written.
/// * A link planted after this check and before the open in
///   [`crate::util::fs::refuse_unwritable_existing`] makes that open fail. On Unix the open uses
///   `O_NOFOLLOW`, so the error is `ELOOP`. It is an `io::Error`, and nothing is written. (Where
///   the open has no `O_NOFOLLOW`, the open follows the link and this outcome does not apply.)
/// * A link planted after that open is REPLACED by a regular file, at the `rename` in
///   `util::fs::atomic_write`. The link's target is not changed, and the call reports success.
///   The first bullet above calls that outcome wrong. This interval is many steps wide:
///   `check_write`, `observe_write` (Linux), `metadata`, the staging file create, `write_all`,
///   `set_permissions` and then the `rename`. It grows with the size of the document. If the link
///   is planted before the `metadata` call, the new file takes the mode of the link's target,
///   because `metadata` follows the link.
///
/// The last outcome is accepted because no outcome writes THROUGH the link. A write through the
/// link would change a file the repository does not own.
pub(crate) fn refuse_write_through_symlink(path: &std::path::Path) -> anyhow::Result<()> {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return Ok(());
    };
    if !meta.file_type().is_symlink() {
        return Ok(());
    }
    let label = crate::librarian::text::twin_write::document_label(path);
    Err(
        crate::librarian::tools::LibrarianRecoverableError::with_hint(
            // The document by its label, and not where the link points: a link target is an
            // absolute path, and a refusal never names one.
            format!(
                "refusing to write {label}: it is a symbolic link, so the write would modify a \
                 file the link points at rather than this path"
            ),
            "Nothing was written. A symbolic link is never written through, so the librarian \
         refuses to write this path (it can still move or delete a catalogued link itself). If the link points at a file inside this repository, change that file \
         under its own id; if it points outside, edit the target directly with your file tools, \
         or replace the link with a regular file if this path should hold its own content.",
        ),
    )
}

/// Write `contents` to `path` — a path the CATALOG (or a document's frontmatter) supplied — unless
/// the path is a symbolic link ([`refuse_write_through_symlink`]) or resolves outside the root the
/// caller manages ([`refuse_catalogued_path_outside_repo`]; `roots` is `tools::managed_roots`, or
/// empty where the caller has none, in which case only the repositories the spelling names are
/// available to judge by).
///
/// The one door the librarian's "rewrite a catalogued file" writers go through, so a fourth writer
/// added later takes the guard by calling this rather than by remembering it.
///
/// **The write replaces the document atomically** (`util::fs::atomic_write`: a staging file in the
/// same directory, then a rename). A write that fails, for example on a full disk, leaves the old
/// bytes in place, and no staging file remains. So an `io::Error` from this function means the
/// document is unchanged. The order of the steps is fixed: the symbolic-link refusal, the
/// outside-repository refusal, [`crate::util::fs::refuse_unwritable_existing`], then the write.
/// For a link that appears during the call, see [`refuse_write_through_symlink`].
///
/// Five consequences of a replace, all accepted (plan `2026-11-14-atomic-catalogued-write-door`,
/// rulings A-R2 and A-R7):
///
/// * A rename replaces a read-only file. The probe asks the file first, so a document that was
///   refused before is still refused.
/// * A replace needs write and search permission on the DIRECTORY. A writable document in a
///   read-only directory is now refused. The old in-place write needed only the file's own
///   permission.
/// * The new file belongs to the writer. Owner, group, ACLs and extended attributes are not kept,
///   and a hard link to the document is broken. The mode is kept (without setuid and setgid).
/// * A document that is a bind-mount point fails with `EBUSY`, because a rename cannot replace a
///   mount point.
/// * The write needs free space equal to the size of the document, because the staging file and
///   the old file exist together until the rename.
///
/// A refusal for want of write permission on the directory carries a hint that says the
/// directory must be writable (see `explain_denied_replace`).
///
/// Not fsynced: atomic against a failed write, not durable across power loss.
///
/// Returns `anyhow::Error` (the refusal is a recoverable error, an `io::Error` is wrapped) so a
/// caller's `?` and `.with_context` read the same as they did over `std::fs::write`. Every caller
/// passes text, so `contents` is `impl AsRef<str>`.
pub(crate) fn write_catalogued_file(
    roots: &[std::path::PathBuf],
    path: &std::path::Path,
    contents: impl AsRef<str>,
) -> anyhow::Result<()> {
    refuse_write_through_symlink(path)?;
    refuse_catalogued_path_outside_repo(roots, path, "write")?;
    crate::util::fs::refuse_unwritable_existing(path)?;
    crate::util::fs::atomic_write(path, contents.as_ref()).map_err(explain_denied_replace)?;
    Ok(())
}

/// The error of a failed replace, as an `anyhow::Error`. On Unix an `EACCES` from the replace gets
/// one line of context: the probe passed, so the document is writable, and an agent that sees only
/// "Permission denied" would look at the file mode and find no lead. The replace needs write and
/// search permission on the directory that holds the document. The text does not spell a path.
///
/// The test is on the raw OS error. `atomic_write` also returns `PermissionDenied` for a refusal
/// by the protected-files guard, and that error has no OS error, so it gets no hint (the hint
/// would be wrong for it). The context wraps the `io::Error`, so the error stays reachable with
/// `downcast_ref::<std::io::Error>()`.
fn explain_denied_replace(e: std::io::Error) -> anyhow::Error {
    #[cfg(unix)]
    if e.raw_os_error() == Some(libc::EACCES) {
        return anyhow::Error::new(e).context(
            "the directory that holds the document must be writable, because replacing the \
             document needs write permission on that directory",
        );
    }
    anyhow::Error::new(e)
}

/// [`refuse_path_outside_root`] for a catalog-supplied FILE path, against the root [`door_root`]
/// names; a path for which no root can be named is not checked (only the leaf rule applies).
///
/// This is the question the LEAF rule cannot ask: a row whose parent directory is a link out of
/// the repository. Such a row arises when a directory is swapped for a link after indexing, and
/// older catalogs hold rows the walk minted through a symlinked `force_include` anchor (the walk
/// and reclamation now judge both through the read door, `read_door`), and every writer that
/// takes `row.abs_path` would then write, move or delete a file the repository does not own.
/// A link whose target stays INSIDE the repository is untouched: a symlinked tracker directory
/// is a legitimate setup.
///
/// **One function for every verb.** `doc(update)` and every other writer reach it through
/// [`write_catalogued_file`]; `doc(create)` and `doc(move)` call it for the path they are about to
/// create (before the rename or the `create_dir_all`, so a refusal leaves nothing created or
/// moved) and [`refuse_catalogued_dir_outside_repo`], the same decision for a directory, serves
/// `doc(move)`'s source and `doc(delete)`. `doc(delete)` also names its root with
/// [`managed_base`] rather than the lexical `containing_root`. The verbs therefore ask one
/// question; the test
/// `every_verb_admits_a_row_spelled_through_a_link_to_the_managed_project` (and its F2 twin)
/// pins the verdict of `doc(move)` and `doc(create)`; `doc(delete)`'s is pinned by
/// `the_derived_arm_refuses_a_target_behind_a_link_out_of_the_repository`.
pub(crate) fn refuse_catalogued_path_outside_repo(
    roots: &[std::path::PathBuf],
    path: &std::path::Path,
    verb: &str,
) -> anyhow::Result<()> {
    match door_root(roots, path) {
        Some(root) => refuse_path_outside_root(path, &root, verb),
        None => Ok(()),
    }
}

/// [`refuse_catalogued_path_outside_repo`] for a DIRECTORY (the parent of a leaf that may itself
/// be a link, which `doc(move)` and `doc(delete)` act on without following): the same root, the
/// same containment test, applied to `dir` itself. A probe child names the directory's own
/// ancestors, `dir` included, as the candidates; it is never created or opened.
pub(crate) fn refuse_catalogued_dir_outside_repo(
    roots: &[std::path::PathBuf],
    dir: &std::path::Path,
    verb: &str,
) -> anyhow::Result<()> {
    let probe = dir.join(".codescout-door-probe");
    match door_root(roots, &probe) {
        Some(root) => refuse_path_outside_root(dir, &root, verb),
        None => Ok(()),
    }
}

/// The root a catalogued path is judged against: the one place that decision is made.
///
/// **Invariant: the judging root is reachable from the confinement root without crossing a
/// symbolic link; when no such inner root exists, the confinement root itself is used.**
///
/// * The *confinement root* (`managed_base`) is where the spelling says the path lives inside
///   what the caller manages.
/// * The *refinement* is the nearest ancestor of the spelling that is a repository (`.git`, not
///   itself a link) and that is reached from the confinement root by plain directories only. It
///   narrows the root where a managed root holds several repositories (a legacy `[[roots]]`
///   umbrella, an unrelated active project listed first, a nested repository or submodule): a
///   link from one repository into another stays inside the umbrella and must still be refused.
/// * The "without crossing a link" clause is what keeps the refinement honest. A candidate found
///   BELOW a link (`P/up -> ..`, row `P/up/S/docs/x.md`) is whatever the link points at, here the
///   sibling repository `S`; judged against `S` the write looks inside and lands in a repository
///   the project does not own. Such a candidate is skipped and the walk goes on upward, so the
///   answer is `P`, and the resolution (`S/...`) is then outside it.
///
/// With no confinement root (a row no managed root contains, spelled through no link to one) the
/// outermost repository on the spelling is the anchor and the same rule applies from there; with
/// no repository either there is nothing to compare against and `None` is returned.
///
/// There is deliberately no "the resolution lies under some managed root, so accept" shortcut: a
/// foreign repository's row that resolves into a managed project is the very case that must be
/// refused. Known and accepted: a foreign repository that links to a managed root ITSELF
/// (`Q/linkP -> P`) is indistinguishable from a project registered under its canonical path and
/// reached through a link (`home/proj -> data/proj`), and is admitted; a foreign link to a
/// SUBDIRECTORY of a managed root names no root and is refused. The table of layouts that
/// pins every verdict is `door_layout_table` in `link_dir_tests.rs`.
pub(crate) fn door_root(
    roots: &[std::path::PathBuf],
    path: &std::path::Path,
) -> Option<std::path::PathBuf> {
    let base = managed_base(roots, path);
    // Nearest first. Candidates above the confinement root are harmless: `descends_without_link`
    // never accepts one (it is not below the anchor), so they only matter for the no-root case.
    let repos: Vec<&std::path::Path> = path.ancestors().skip(1).filter(|a| holds_git(a)).collect();
    let anchor: std::path::PathBuf = match &base {
        Some(b) => b.clone(),
        None => (*repos.last()?).to_path_buf(),
    };
    let refined = repos.iter().find(|c| descends_without_link(&anchor, c));
    Some(refined.map_or(anchor, |c| (*c).to_path_buf()))
}

/// Do the components from `anchor` down to `candidate` (candidate included) contain no symbolic
/// link, and no climb out of the anchor? `candidate` must lie under `anchor` lexically; one that
/// does not is never reachable.
///
/// The walk keeps a lexical cursor and a depth. A name is pushed and must exist as a non-symlink
/// entry (failing closed on `symlink_metadata` error, because `holds_git` has already succeeded
/// through `candidate`). A `..` directly after such a name is an exact pop (the name was a plain
/// directory, so its parent is the cursor's previous value), which keeps `W/Z/../P` the same
/// place as `W/P`; a `..` at depth zero would climb out of the anchor (`P/../Q` merely STARTS
/// with `P`) and is refused. A `..` after a LINK never gets that far: the link is refused when it
/// is pushed, because the link's target, not its spelled parent, is what `..` would climb out of.
/// Refusing every `..` (the first version) let a path with one, below a SHALLOWER anchor, fall
/// back to that anchor and admit a write into a sibling nested repository. (`.` and a doubled
/// separator never appear: `Path::components` drops them on Unix, and the Windows normaliser
/// skips them too, so `P/./docs` and `P//docs` are the plain paths they spell.)
/// When `candidate` IS the anchor there is nothing to descend and it is accepted, even if the
/// anchor was itself reached through a link: that happens when `managed_base` names a link as the
/// confinement root (a project reached through `home/proj -> data/proj`, row C1) and when, with no
/// confinement root, the anchor is the repository a foreign spelling claims (row Y1a).
///
/// On Windows, `anchor` and `candidate` can spell the same prefix differently (for example a
/// canonicalized `\\?\C:\…` root against a plain `C:\…` / `C:/…` `[[roots]]` entry or a
/// forward-slash `//?/C:/…` spelling), so raw `Path::strip_prefix` cannot match them. Both sides
/// are normalised through [`crate::librarian::tools::windows_comparable`], keeping `door_root`
/// consistent with `containing_root` and `rel_path_below`, while probing `candidate`'s own
/// spelling so Win32 normalisation (such as trailing-dot names) agrees with `holds_git`.
fn descends_without_link(anchor: &std::path::Path, candidate: &std::path::Path) -> bool {
    descends_without_link_with(anchor, candidate, cfg!(windows), path_is_plain_entry)
}

/// True only when `symlink_metadata` succeeds and `path` is not a symbolic link. Fails closed on
/// error so an unreadable or missing component (such as a spelling mismatch against what
/// `holds_git` resolved) is never treated as a plain directory.
fn path_is_plain_entry(path: &std::path::Path) -> bool {
    matches!(
        std::fs::symlink_metadata(path),
        Ok(m) if !m.file_type().is_symlink()
    )
}

enum DescentStep<'a> {
    Normal(&'a std::ffi::OsStr),
    ParentDir,
}

/// Pure core of [`descends_without_link`], parameterised on `windows` (matching
/// `tools::rel_path_below`) and the plain-entry probe so unit tests on any host exercise the exact
/// Windows mixed-spelling descent path.
fn descends_without_link_with(
    anchor: &std::path::Path,
    candidate: &std::path::Path,
    windows: bool,
    is_plain: impl FnMut(&std::path::Path) -> bool,
) -> bool {
    if let (true, Some(anchor_str), Some(cand_str)) = (windows, anchor.to_str(), candidate.to_str())
    {
        let Some((base, steps)) = windows_descent(anchor_str, cand_str) else {
            return false;
        };
        return walk_descent(base, steps, is_plain);
    }

    // Unix, and the non-UTF-8 fallback on Windows (which refuses mixed-spelling refinement and
    // leaves the wider anchor).
    let Ok(below) = candidate.strip_prefix(anchor) else {
        return false;
    };
    let mut steps = Vec::new();
    for c in below.components() {
        match c {
            std::path::Component::Normal(seg) => steps.push(DescentStep::Normal(seg)),
            std::path::Component::ParentDir => steps.push(DescentStep::ParentDir),
            _ => return false,
        }
    }
    walk_descent(anchor.to_path_buf(), steps, is_plain)
}

/// Shared depth-tracked descent walk for both the Windows and non-Windows branches.
fn walk_descent<'a>(
    mut cur: std::path::PathBuf,
    steps: impl IntoIterator<Item = DescentStep<'a>>,
    mut is_plain: impl FnMut(&std::path::Path) -> bool,
) -> bool {
    let mut depth = 0usize;
    for step in steps {
        match step {
            DescentStep::Normal(seg) => {
                cur.push(seg);
                depth += 1;
                if !is_plain(&cur) {
                    return false;
                }
            }
            DescentStep::ParentDir if depth > 0 => {
                cur.pop();
                depth -= 1;
            }
            DescentStep::ParentDir => return false,
        }
    }
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowsRoot {
    /// Plain `//srv/share` UNC path. Note: `\\?\UNC\srv\share` normalises through
    /// `tools::windows_comparable` to `UNC/srv/share` (`Relative`), matching `containing_root`'s
    /// existing behaviour, so verbatim UNC and plain UNC do not cross-match.
    Unc,
    /// Single leading slash (`/`), current-drive rooted.
    Rooted,
    /// Drive-rooted path (`C:/...`), distinct from bare/drive-relative `C:` or `C:foo`
    /// (`Relative`) so a bare drive anchor never matches `C:/...`.
    DriveRooted(u8),
    /// Relative path, bare/drive-relative `C:` / `C:foo`, or `UNC/...` from `\\?\UNC\...`.
    Relative,
}

/// Root class and byte length of the root prefix of a `windows_comparable` string.
fn split_windows_root(s: &str) -> (WindowsRoot, usize) {
    if s.starts_with("//") {
        (WindowsRoot::Unc, 2)
    } else if s.starts_with('/') {
        (WindowsRoot::Rooted, 1)
    } else {
        let bytes = s.as_bytes();
        if bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && bytes[2] == b'/'
        {
            (WindowsRoot::DriveRooted(bytes[0]), 3)
        } else {
            (WindowsRoot::Relative, 0)
        }
    }
}

/// Non-empty, non-`.` segments of `s[start..]` with their `(start, end)` byte offsets in `s`,
/// preserving `..` for the caller's depth-tracked walk.
fn windows_segments_with_spans(s: &str, start: usize) -> Vec<(&str, usize, usize)> {
    let mut out = Vec::new();
    let mut pos = start;
    for seg in s[start..].split('/') {
        let end = pos + seg.len();
        if !seg.is_empty() && seg != "." {
            out.push((seg, pos, end));
        }
        pos = end + 1;
    }
    out
}

/// Build `(candidate_anchor_prefix, descent_steps)` for Windows mixed-spelling paths, or `None`
/// when `candidate` is not lexically at or below `anchor` on a component boundary or contains an
/// embedded Windows drive prefix in its descended segments.
///
/// The returned base is sliced from `candidate` (not `anchor`) so every `is_plain` probe uses
/// `candidate`'s own spelling and agrees with Win32 normalisation as `holds_git` saw it.
fn windows_descent<'a>(
    anchor: &str,
    candidate: &'a str,
) -> Option<(std::path::PathBuf, Vec<DescentStep<'a>>)> {
    let anchor_norm = crate::librarian::tools::windows_comparable(anchor);
    let cand_norm = crate::librarian::tools::windows_comparable(candidate);
    // `windows_comparable` only performs 1-for-1 `\` -> `/` replacement and optional 4-byte
    // `//?/` stripping, so byte offsets in `cand_norm` map 1-to-1 onto `candidate[verbatim_len..]`.
    let cand_verbatim_len = candidate.len() - cand_norm.len();

    let (anchor_root, anchor_root_len) = split_windows_root(&anchor_norm);
    let (cand_root, cand_root_len) = split_windows_root(&cand_norm);
    if anchor_root != cand_root {
        return None;
    }

    let anchor_segs = windows_segments_with_spans(&anchor_norm, anchor_root_len);
    let cand_segs = windows_segments_with_spans(&cand_norm, cand_root_len);
    if anchor_segs.is_empty() && anchor_root == WindowsRoot::Relative {
        return cand_segs
            .is_empty()
            .then(|| (std::path::PathBuf::from(candidate), Vec::new()));
    }
    if cand_segs.len() < anchor_segs.len()
        || !anchor_segs
            .iter()
            .zip(&cand_segs)
            .all(|((a, _, _), (c, _, _))| a == c)
    {
        return None;
    }

    let base_end_in_norm = if let Some(&(_, _, end)) = anchor_segs
        .len()
        .checked_sub(1)
        .and_then(|last| cand_segs.get(last))
    {
        end
    } else {
        cand_root_len
    };
    let base = std::path::PathBuf::from(&candidate[..cand_verbatim_len + base_end_in_norm]);

    let mut steps = Vec::with_capacity(cand_segs.len() - anchor_segs.len());
    for &(_, start, end) in &cand_segs[anchor_segs.len()..] {
        let seg = &candidate[cand_verbatim_len + start..cand_verbatim_len + end];
        if seg == ".." {
            steps.push(DescentStep::ParentDir);
        } else if has_windows_drive_prefix(seg) {
            return None;
        } else {
            steps.push(DescentStep::Normal(std::ffi::OsStr::new(seg)));
        }
    }
    Some((base, steps))
}

/// True when `seg` starts with a Windows drive prefix (`C:` or `C:foo`). Pushing such a segment
/// onto a `PathBuf` on Windows replaces the cursor instead of descending, just as
/// `Component::Prefix` is refused by the non-Windows loop.
fn has_windows_drive_prefix(seg: &str) -> bool {
    let bytes = seg.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// The confinement root of `path`: the FIRST managed root, in the caller's order, that either
/// lexically contains the spelling (`tools::containing_root`, which this function wraps per root
/// and which no verb now calls directly) or has an ancestor of the spelling that resolves to it. In the second
/// case the confinement root is the SHALLOWEST such ancestor (a project registered under its
/// canonical path while rows keep the spelling of a link to it: `home/proj/x.md` against a
/// root of `data/proj`).
///
/// Both clauses live in one loop, in root order, so that two spellings of one file give one
/// answer FOR A FIXED ROOT ORDER: with an unrelated root listed first the lexical test of a LATER
/// root must not win over a resolving ancestor of an EARLIER one. The order itself is part of
/// the input and the verdict can depend on it (rows X6, X6b and C5 against C5c: known, not
/// changed); the callers fix it (`tools::managed_roots`: the active project's git root and project
/// root first, then the workspace roots in file order), so one running server asks one question. The shallowest ancestor keeps a link back into
/// the same project (`home/proj/self -> data/proj`) from shifting the anchor inward and so
/// admitting candidates the plain spelling would not. Only an ancestor that resolves to a root
/// EXACTLY counts.
///
/// `skip(1)` leaves out the path itself: a leaf that resolves exactly to a managed root is a
/// link, which the leaf rule refuses first for writes, and for every other verb it is the root
/// directory judged against itself either way, so `skip(0)` is equivalent (a mutant of it
/// survives, on purpose, and is recorded in the issue).
pub(crate) fn managed_base(
    roots: &[std::path::PathBuf],
    path: &std::path::Path,
) -> Option<std::path::PathBuf> {
    // The ancestors' resolutions do not depend on the root, so they are made at most once per call,
    // and only when some root fails the lexical test: the same answers as resolving them per root.
    let mut resolved_ancestors: Option<Vec<(&std::path::Path, Option<std::path::PathBuf>)>> = None;
    for root in roots {
        if crate::librarian::tools::containing_root(std::slice::from_ref(root), path).is_some() {
            return Some(root.clone());
        }
        let resolved_root = resolve_through_existing_ancestor(root);
        let ancestors = resolved_ancestors.get_or_insert_with(|| {
            path.ancestors()
                .skip(1)
                .map(|a| (a, canonicalize_counted(a).ok()))
                .collect()
        });
        let shallowest = ancestors
            .iter()
            .rfind(|(_, resolved)| resolved.as_ref() == Some(&resolved_root));
        if let Some((a, _)) = shallowest {
            return Some(a.to_path_buf());
        }
    }
    None
}

/// Is `dir` a repository, by the marker alone: any `.git` entry (directory, file for a submodule
/// or linked worktree, or a link, dangling or not) seen WITHOUT following it. One rule for every
/// kind of marker: `exists()` followed links, so a `.git` link to a directory made a repository
/// and a dangling one made none (rows X3 and X3b disagreed). A candidate that is itself a link needs
/// no test here: [`descends_without_link`] rejects it unless it is the anchor.
fn holds_git(dir: &std::path::Path) -> bool {
    std::fs::symlink_metadata(dir.join(".git")).is_ok()
}

/// Refuse a `path` that does not resolve to somewhere under `root`.
///
/// The deepest EXISTING ancestor of `path` is canonicalized and the not-yet-existing components
/// below it are appended verbatim; the result must be under `root` resolved the same way (a root
/// that does not exist yet, under a symlinked ancestor such as `/tmp` -> `/private/tmp`, must
/// still match what is created below it). An unresolved `..` is refused rather than trusted:
/// `starts_with` is component-wise and would match a root the `..` escapes. Call it BEFORE
/// `create_dir_all`, which would otherwise build the escaping directories before anything is
/// refused. `verb` names the operation in the message ("create", "write", "move", "delete").
///
/// Why not `validate_write_path`: it also admits the system temp dir and the server's working
/// directory as write roots, so a link into either would pass, and the librarian holds no
/// `PathSecurityConfig`. The question here is narrower: stay inside this repo root.
///
/// DUPLICATION, noted so the unification is a follow-up: [`resolve_through_existing_ancestor`]
/// is the same walk as `canonicalize_through_existing_ancestor` in `src/util/path_security.rs`,
/// which is private there and was off limits to the change that added this. A shared, public
/// form would let both call one implementation.
///
/// Limit: the check and the later write are separate syscalls, so a link planted between them
/// still wins.
pub(crate) fn refuse_path_outside_root(
    path: &std::path::Path,
    root: &std::path::Path,
    verb: &str,
) -> anyhow::Result<()> {
    use std::path::Component;
    let resolved = resolve_through_existing_ancestor(path);
    let root_resolved = resolve_through_existing_ancestor(root);
    let unresolved_dotdot = resolved
        .components()
        .any(|c| matches!(c, Component::ParentDir));
    if unresolved_dotdot || !resolved.starts_with(&root_resolved) {
        return Err(
            crate::librarian::tools::LibrarianRecoverableError::with_hint(
                format!(
                    "refusing to {verb} {}: it resolves outside the repository root",
                    crate::librarian::text::twin_write::document_label(path)
                ),
                "Nothing was changed. The path passes through a symbolic link, or a `..` that \
                 could not be resolved, that leaves the repository root. Use a path that stays \
                 inside it, or replace the link with a real directory.",
            ),
        );
    }
    Ok(())
}

/// `path` canonicalized as far as it exists: the deepest ancestor `fs::canonicalize` accepts is
/// resolved and the components below it are appended verbatim, `..` included.
///
/// Limit: `canonicalize` also fails for a dangling link or an unreadable component, and the walk
/// then stops ABOVE it and keeps it as written, so such a link is not followed here.
pub(crate) fn resolve_through_existing_ancestor(path: &std::path::Path) -> std::path::PathBuf {
    use std::path::Component;
    let mut below: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = path;
    loop {
        if let Ok(canon) = canonicalize_counted(cur) {
            return below.iter().rev().fold(canon, |acc, c| acc.join(c));
        }
        let Some(up) = cur.parent() else {
            return path.to_path_buf();
        };
        match cur.components().next_back() {
            Some(Component::Normal(n)) => below.push(n.to_os_string()),
            Some(Component::ParentDir) => below.push("..".into()),
            _ => return path.to_path_buf(),
        }
        cur = up;
    }
}
// Test-only tally of the path resolutions `managed_base` asks the OS for. Thread-local, so a test
// counts its own resolutions while others run in parallel (the same shape as
// `path_security::RESOLVES`).
#[cfg(test)]
thread_local! {
    pub(crate) static CANONICALIZES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `fs::canonicalize`, counted under test. Each call costs one `readlink` per path component, which
/// is why the callers below resolve a path once per call, not once per root.
fn canonicalize_counted(path: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    #[cfg(test)]
    CANONICALIZES.with(|n| n.set(n.get() + 1));
    std::fs::canonicalize(path)
}

/// Escape SQL `LIKE` wildcard characters (`%`, `_`) and the escape character
/// itself (`\`) in a *needle* (user-supplied pattern) before interpolating it
/// into a `LIKE` clause. Callers MUST pair this with `ESCAPE '\\'` on the SQL
/// side — this function only prepares the bound parameter, it does not touch
/// the query text.
pub(crate) fn escape_like_pattern(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `doctor` judges every catalogued file, and each judgement asks `managed_base` for its
    /// confinement root. A path that no root contains used to be resolved once PER ROOT (the
    /// root, then every ancestor of the path), so one run over 7,294 rows made about 1.24 million
    /// `readlink` calls. The ancestors' resolutions do not depend on the root: one call must
    /// resolve each root once and each ancestor once.
    #[test]
    fn a_path_no_root_contains_is_resolved_once_not_once_per_root() {
        let outside = tempfile::tempdir().unwrap();
        let file = outside.path().join("a/b/c/d/f.md");
        let guards: Vec<tempfile::TempDir> = (0..4).map(|_| tempfile::tempdir().unwrap()).collect();
        let roots: Vec<std::path::PathBuf> =
            guards.iter().map(|d| d.path().to_path_buf()).collect();
        let ancestors = file.ancestors().skip(1).count();

        let before = CANONICALIZES.with(|n| n.get());
        let base = managed_base(&roots, &file);
        let resolved = CANONICALIZES.with(|n| n.get()) - before;

        assert_eq!(base, None, "no root contains or resolves to this path");
        assert!(
            resolved <= roots.len() + ancestors,
            "{resolved} resolutions for {} roots and {ancestors} ancestors: each root and each \
         ancestor may be resolved once per call, not once per root",
            roots.len()
        );
    }

    #[test]
    fn escape_like_pattern_escapes_percent() {
        assert_eq!(escape_like_pattern("100%"), "100\\%");
    }

    #[test]
    fn escape_like_pattern_escapes_underscore() {
        assert_eq!(escape_like_pattern("foo_bar"), "foo\\_bar");
    }

    #[test]
    fn escape_like_pattern_escapes_backslash() {
        assert_eq!(escape_like_pattern("a\\b"), "a\\\\b");
    }

    #[test]
    fn escape_like_pattern_passes_through_ordinary_chars() {
        assert_eq!(escape_like_pattern("docs/trackers.md"), "docs/trackers.md");
    }

    #[test]
    fn escape_like_pattern_combined_input() {
        assert_eq!(escape_like_pattern("50%_off\\sale"), "50\\%\\_off\\\\sale");
    }

    #[test]
    fn normalize_is_noop_on_unix_style_input() {
        assert_eq!(normalize_rel_path("docs/specs/a.md"), "docs/specs/a.md");
    }

    #[cfg(windows)]
    #[test]
    fn normalize_replaces_backslash_on_windows() {
        assert_eq!(normalize_rel_path("docs\\specs\\a.md"), "docs/specs/a.md");
    }

    /// DRY gate: the Rust-side LIKE-escape idiom (the `.replace(...)` call
    /// that escapes a literal percent sign for a `LIKE` pattern — the
    /// distinctive middle step of the backslash / percent / underscore
    /// triple-replace) must appear exactly once in the tree — inside
    /// `escape_like_pattern` itself. A second occurrence means someone
    /// copy-pasted the idiom instead of calling the helper, which is exactly
    /// the footgun that produced the unescaped-LIKE bug in `resolve_cite_ref`
    /// (see docs/issues/archive/2026-07-17-like-escape-idiom-duplicated-no-shared-helper.md).
    #[test]
    fn like_escape_idiom_is_not_inlined_outside_helper() {
        let needle: String = [
            '.', 'r', 'e', 'p', 'l', 'a', 'c', 'e', '(', '\'', '%', '\'', ',', ' ', '"', '\\',
            '\\', '%', '"', ')',
        ]
        .into_iter()
        .collect();
        // Forward-slash normalised on both sides of the comparison below.
        // `CARGO_MANIFEST_DIR` is OS-shaped (`D:\a\codescout\codescout` on
        // Windows), and walkdir appends OS separators to it, so the actual hit
        // came out mixed (`...codescout/src\librarian\util.rs`) while the
        // expected value used forward slashes throughout. See
        // docs/issues/archive/2026-08-06-windows-doctor-rehome-and-index-lock-tests-fail.md
        let root = normalize_rel_path(concat!(env!("CARGO_MANIFEST_DIR"), "/src"));
        let mut hits: Vec<String> = Vec::new();
        for entry in walkdir::WalkDir::new(&root)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(path) else {
                continue;
            };
            let count = content.matches(needle.as_str()).count();
            if count > 0 {
                hits.push(format!(
                    "{} ({count})",
                    normalize_rel_path(&path.display().to_string())
                ));
            }
        }
        assert_eq!(
            hits,
            vec![format!("{root}/librarian/util.rs (1)")],
            "LIKE-escape idiom must appear only inside escape_like_pattern; \
             route new call sites through crate::librarian::util::escape_like_pattern \
             instead of re-inlining the idiom by hand — found: {hits:?}"
        );
    }

    /// The names in `dir` that an interrupted or failed `atomic_write` would leave behind.
    fn staging_files(dir: &std::path::Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".tmp"))
            .collect()
    }

    /// The `io::Error` the door wrapped, if its error holds one.
    #[cfg(unix)]
    fn io_kind(e: &anyhow::Error) -> Option<std::io::ErrorKind> {
        e.downcast_ref::<std::io::Error>().map(|io| io.kind())
    }

    /// The start of the line the door adds to an `EACCES` from the replace.
    #[cfg(unix)]
    const DIRECTORY_HINT: &str = "the directory that holds the document must be writable";

    #[test]
    fn a_write_replaces_the_document_and_leaves_no_staging_file() {
        let dir = tempfile::tempdir().unwrap();
        let roots = vec![dir.path().to_path_buf()];
        let doc = dir.path().join("doc.md");
        std::fs::write(&doc, "old\n").unwrap();

        write_catalogued_file(&roots, &doc, "new\n").unwrap();

        assert_eq!(std::fs::read_to_string(&doc).unwrap(), "new\n");
        assert_eq!(staging_files(dir.path()), Vec::<String>::new());
    }

    /// `repo_name::write` creates its file through the door.
    #[test]
    fn a_missing_target_is_created_and_leaves_no_staging_file() {
        let dir = tempfile::tempdir().unwrap();
        let roots = vec![dir.path().to_path_buf()];
        let doc = dir.path().join("fresh.md");

        write_catalogued_file(&roots, &doc, "created\n").unwrap();

        assert_eq!(std::fs::read_to_string(&doc).unwrap(), "created\n");
        assert_eq!(staging_files(dir.path()), Vec::<String>::new());
    }

    /// A replace needs write and search permission on the DIRECTORY (ruling A-R7). The old
    /// in-place write needed only the file's own permission, so this pins the new behaviour: the
    /// write is refused, the old bytes stay, and no staging file is left.
    #[cfg(unix)]
    #[test]
    fn a_write_in_a_read_only_directory_is_refused_and_leaves_the_old_bytes() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let roots = vec![dir.path().to_path_buf()];
        let docs = dir.path().join("docs");
        std::fs::create_dir(&docs).unwrap();
        let doc = docs.join("doc.md");
        std::fs::write(&doc, "old\n").unwrap();
        std::fs::set_permissions(&docs, std::fs::Permissions::from_mode(0o555)).unwrap();
        if std::fs::File::create(docs.join("probe")).is_ok() {
            // A process that ignores directory modes (root) cannot show the refusal.
            std::fs::set_permissions(&docs, std::fs::Permissions::from_mode(0o755)).unwrap();
            return;
        }

        let result = write_catalogued_file(&roots, &doc, "new\n");
        std::fs::set_permissions(&docs, std::fs::Permissions::from_mode(0o755)).unwrap();

        let e = result.expect_err("a replace in a read-only directory must be refused");
        assert_eq!(
            io_kind(&e),
            Some(std::io::ErrorKind::PermissionDenied),
            "{e:#}"
        );
        assert!(
            format!("{e:#}").contains(DIRECTORY_HINT),
            "an EACCES from the replace names the directory: {e:#}"
        );
        assert_eq!(std::fs::read_to_string(&doc).unwrap(), "old\n");
        assert_eq!(staging_files(&docs), Vec::<String>::new());
    }

    /// `atomic_write` also returns `PermissionDenied` when the protected-files guard refuses the
    /// content. That error has no OS error, and the directory is not its cause, so it must not
    /// get the directory hint. The file is a loaded-config name (`.codescout/project.toml`) and the
    /// new text is not TOML.
    #[cfg(unix)]
    #[test]
    fn a_protected_file_refusal_does_not_carry_the_directory_hint() {
        let dir = tempfile::tempdir().unwrap();
        let roots = vec![dir.path().to_path_buf()];
        let config_dir = dir.path().join(".codescout");
        std::fs::create_dir(&config_dir).unwrap();
        let doc = config_dir.join("project.toml");
        std::fs::write(&doc, "[security]\nprofile = \"default\"\n").unwrap();

        let e = write_catalogued_file(&roots, &doc, "not toml [\n")
            .expect_err("the protected-files guard must refuse this content");

        assert_eq!(
            io_kind(&e),
            Some(std::io::ErrorKind::PermissionDenied),
            "{e:#}"
        );
        assert_eq!(
            e.downcast_ref::<std::io::Error>().unwrap().raw_os_error(),
            None,
            "a guard refusal has no OS error: {e:#}"
        );
        assert!(
            !format!("{e:#}").contains(DIRECTORY_HINT),
            "the directory is not the cause of a guard refusal: {e:#}"
        );
        assert_eq!(
            std::fs::read_to_string(&doc).unwrap(),
            "[security]\nprofile = \"default\"\n"
        );
        assert_eq!(staging_files(&config_dir), Vec::<String>::new());
    }

    /// A rename would replace a mode-0444 file, so the door asks the file first (ruling A-R2).
    /// Mutation named: a bare `atomic_write` without the probe replaces the file and fails this.
    #[cfg(unix)]
    #[test]
    fn a_read_only_document_is_still_refused_and_unchanged() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let roots = vec![dir.path().to_path_buf()];
        let doc = dir.path().join("doc.md");
        std::fs::write(&doc, "old\n").unwrap();
        std::fs::set_permissions(&doc, std::fs::Permissions::from_mode(0o444)).unwrap();
        if std::fs::OpenOptions::new().write(true).open(&doc).is_ok() {
            // A process that ignores file modes (root) cannot show the refusal.
            return;
        }

        let e = write_catalogued_file(&roots, &doc, "new\n")
            .expect_err("a read-only document must stay refused");

        assert_eq!(
            io_kind(&e),
            Some(std::io::ErrorKind::PermissionDenied),
            "{e:#}"
        );
        assert!(
            !format!("{e:#}").contains(DIRECTORY_HINT),
            "the probe refused, not the replace, so the directory is not the cause: {e:#}"
        );
        assert_eq!(std::fs::read_to_string(&doc).unwrap(), "old\n");
        assert_eq!(staging_files(dir.path()), Vec::<String>::new());
    }

    #[cfg(unix)]
    #[test]
    fn the_document_keeps_its_exec_bit_and_a_private_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let roots = vec![dir.path().to_path_buf()];
        for mode in [0o755, 0o600] {
            let doc = dir.path().join(format!("doc-{mode:o}.md"));
            std::fs::write(&doc, "old\n").unwrap();
            std::fs::set_permissions(&doc, std::fs::Permissions::from_mode(mode)).unwrap();

            write_catalogued_file(&roots, &doc, "new\n").unwrap();

            assert_eq!(std::fs::read_to_string(&doc).unwrap(), "new\n");
            let got = std::fs::metadata(&doc).unwrap().permissions().mode() & 0o777;
            assert_eq!(got, mode, "mode {mode:o} must survive the replace");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_at_the_target_is_refused_before_any_write() {
        let dir = tempfile::tempdir().unwrap();
        let roots = vec![dir.path().to_path_buf()];
        let real = dir.path().join("real.md");
        std::fs::write(&real, "real\n").unwrap();
        let link = dir.path().join("link.md");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let e = write_catalogued_file(&roots, &link, "new\n")
            .expect_err("a symbolic link is never written");

        assert_eq!(io_kind(&e), None, "a refusal is not an I/O error: {e:#}");
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "real\n");
        assert!(std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(staging_files(dir.path()), Vec::<String>::new());
    }

    /// A refusal names the document by its label and never by an absolute path, a link target or the
    /// repository root: each of those tells the caller where something is on the machine. The two
    /// write-door refusals and the read-door verdict are asked about with paths whose parts are all
    /// distinct, so a leak of any one of them shows. Mutation: restore the `{target}` in the symlink
    /// refusal, or the `{}` of the resolved path or the root in the outside-root one.
    #[cfg(unix)]
    #[test]
    fn a_refusal_never_names_a_path_a_link_target_or_the_root() {
        let repo = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let secret = elsewhere.path().join("secret-target.md");
        std::fs::write(&secret, "x").unwrap();
        let link = repo.path().join("doc.md");
        std::os::unix::fs::symlink(&secret, &link).unwrap();
        let esc = repo.path().join("esc");
        std::os::unix::fs::symlink(elsewhere.path(), &esc).unwrap();

        let leaf = refuse_write_through_symlink(&link).unwrap_err().to_string();
        let outside = refuse_path_outside_root(&esc.join("x.md"), repo.path(), "write")
            .unwrap_err()
            .to_string();

        for (what, text) in [("symlink", &leaf), ("outside root", &outside)] {
            for part in [
                repo.path().to_str().unwrap(),
                elsewhere.path().to_str().unwrap(),
                "secret-target",
            ] {
                assert!(
                    !text.contains(part),
                    "the {what} refusal names `{part}`: {text}"
                );
            }
        }
        // The label is the file name, or `[[key]]` when the document lies in a git repository (as
        // it does when the temp dir sits below a git root), so both spellings name the document.
        assert!(
            leaf.contains("doc.md") || leaf.contains("[[doc]]"),
            "the document is named: {leaf}"
        );
        assert!(
            outside.contains("x.md") || outside.contains("[[x]]"),
            "the document is named: {outside}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_path_outside_the_roots_is_refused_before_any_write() {
        let dir = tempfile::tempdir().unwrap();
        let roots = vec![dir.path().to_path_buf()];
        let outside = tempfile::tempdir().unwrap();
        let victim = outside.path().join("doc.md");
        std::fs::write(&victim, "outside\n").unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("out")).unwrap();

        let e = write_catalogued_file(&roots, &dir.path().join("out/doc.md"), "new\n")
            .expect_err("a path that leaves the root through a link is refused");

        assert_eq!(io_kind(&e), None, "a refusal is not an I/O error: {e:#}");
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "outside\n");
        assert_eq!(staging_files(outside.path()), Vec::<String>::new());
    }

    #[test]
    fn a_directory_at_the_path_is_an_error_and_nothing_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let roots = vec![dir.path().to_path_buf()];
        let target = dir.path().join("doc.md");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("inner.txt"), "inner\n").unwrap();

        let result = write_catalogued_file(&roots, &target, "new\n");

        assert!(result.is_err(), "a directory is not a document");
        assert!(target.is_dir(), "the directory must not be replaced");
        assert_eq!(
            std::fs::read_to_string(target.join("inner.txt")).unwrap(),
            "inner\n"
        );
        assert_eq!(staging_files(dir.path()), Vec::<String>::new());
    }

    #[test]
    fn descends_without_link_matches_mixed_windows_verbatim_spellings() {
        use std::path::{Path, PathBuf};

        let probe_descend = |anchor: &str, candidate: &str| -> (bool, Vec<PathBuf>) {
            let mut probed = Vec::new();
            let ok =
                descends_without_link_with(Path::new(anchor), Path::new(candidate), true, |p| {
                    probed.push(p.to_path_buf());
                    true
                });
            (ok, probed)
        };

        // Native verbatim root vs forward-slash verbatim candidate: probes MUST use candidate's
        // spelling (`//?/C:/Users/dev/proj`), not anchor's (`\\?\C:\Users\dev\proj`).
        let anchor = r"\\?\C:\Users\dev\proj";
        let cand_base = "//?/C:/Users/dev/proj";
        let (ok, probed) = probe_descend(anchor, "//?/C:/Users/dev/proj/.worktrees/wt");
        assert!(ok, "native verbatim root must match forward-slash child");
        assert_eq!(
            probed,
            vec![
                PathBuf::from(cand_base).join(".worktrees"),
                PathBuf::from(cand_base).join(".worktrees").join("wt"),
            ]
        );

        // Trailing-dot component under mixed spellings (`\\?\C:\P` vs `//?/C:/P/up./S`): the
        // probe must see candidate's non-verbatim `//?/` spelling so Win32 normalisation agrees
        // with `holds_git`, and a probe failure (`false`) must fail closed.
        let (ok, probed) = probe_descend(r"\\?\C:\P", "//?/C:/P/up./S");
        assert!(ok);
        assert_eq!(
            probed,
            vec![
                PathBuf::from("//?/C:/P").join("up."),
                PathBuf::from("//?/C:/P").join("up.").join("S"),
            ]
        );
        let mut failed_probed = Vec::new();
        assert!(!descends_without_link_with(
            Path::new(r"\\?\C:\P"),
            Path::new("//?/C:/P/up./S"),
            true,
            |p| {
                failed_probed.push(p.to_path_buf());
                false
            },
        ));
        assert_eq!(failed_probed, vec![PathBuf::from("//?/C:/P").join("up.")]);

        // Reversed spellings: forward-slash verbatim root vs native backslash candidate.
        let (ok, probed) = probe_descend(cand_base, r"\\?\C:\Users\dev\proj\.worktrees\wt");
        assert!(ok, "forward-slash verbatim root must match native child");
        assert_eq!(
            probed,
            vec![
                PathBuf::from(anchor).join(".worktrees"),
                PathBuf::from(anchor).join(".worktrees").join("wt"),
            ]
        );

        // One side verbatim, one side plain.
        assert!(probe_descend(r"C:\Users\dev\proj", "//?/C:/Users/dev/proj/.worktrees/wt").0);
        assert!(probe_descend(r"\\?\C:\Users\dev\proj", "C:/Users/dev/proj/.worktrees/wt").0);

        // UNC verbatim mixed spellings and plain UNC spellings (each within its own class).
        let (ok, probed) = probe_descend(
            r"\\?\UNC\srv\share\proj",
            "//?/UNC/srv/share/proj/.worktrees/wt",
        );
        assert!(ok, "mixed UNC verbatim spellings must match");
        assert_eq!(
            probed,
            vec![
                PathBuf::from("//?/UNC/srv/share/proj").join(".worktrees"),
                PathBuf::from("//?/UNC/srv/share/proj")
                    .join(".worktrees")
                    .join("wt"),
            ]
        );
        let (ok, probed) = probe_descend(r"\\srv\share", "//srv/share/wt");
        assert!(ok, "plain UNC spellings must match across slash direction");
        assert_eq!(probed, vec![PathBuf::from("//srv/share").join("wt")]);

        // Drive-root anchor and single-slash rooted anchor (`/` kills dropping `== Relative`).
        let (ok, probed) = probe_descend(r"\\?\C:\", "//?/C:/proj");
        assert!(ok, "drive-root anchor must match child on same drive");
        assert_eq!(probed, vec![PathBuf::from("//?/C:/").join("proj")]);
        let (ok, probed) = probe_descend("/", "/a/b");
        assert!(ok, "single-slash rooted anchor must match /a/b");
        assert_eq!(
            probed,
            vec![
                PathBuf::from("/").join("a"),
                PathBuf::from("/").join("a").join("b")
            ]
        );

        // Non-ASCII-alphabetic `:` segment is NOT a Windows drive prefix (kills dropping
        // `is_ascii_alphabetic()`).
        let (ok, probed) = probe_descend(r"\\?\C:\proj", "//?/C:/proj/1:foo/wt");
        assert!(ok, "non-alphabetic 1:foo is not a drive prefix");
        assert_eq!(
            probed,
            vec![
                PathBuf::from("//?/C:/proj").join("1:foo"),
                PathBuf::from("//?/C:/proj").join("1:foo").join("wt"),
            ]
        );

        // `.` and doubled separators are skipped cleanly (both below and above anchor).
        let (ok, probed) = probe_descend(anchor, "//?/C:/Users/dev/proj/./.worktrees//wt/");
        assert!(ok);
        assert_eq!(
            probed,
            vec![
                PathBuf::from(cand_base).join(".worktrees"),
                PathBuf::from(cand_base).join(".worktrees").join("wt"),
            ]
        );
        let (ok, probed) = probe_descend(anchor, "//?/C:/Users//dev/./proj/.worktrees/wt");
        assert!(ok);
        assert_eq!(
            probed,
            vec![
                PathBuf::from("//?/C:/Users//dev/./proj").join(".worktrees"),
                PathBuf::from("//?/C:/Users//dev/./proj")
                    .join(".worktrees")
                    .join("wt"),
            ]
        );
    }

    #[test]
    fn descends_without_link_accepts_equal_paths_in_mixed_windows_spellings() {
        use std::path::Path;

        for (anchor, candidate) in [
            (r"\\?\C:\proj", "//?/C:/proj"),
            (r"\\?\C:\proj\", "//?/C:/proj"),
            ("//?/C:/proj/", r"\\?\C:\proj"),
            ("//?/C:/proj/", r"\\?\C:\proj\"),
            (r"C:\proj", "//?/C:/proj/"),
            (r"\\?\C:\", "//?/C:/"),
            (r"\\?\C:\proj", "//?/C:/proj/."),
            ("", ""),
        ] {
            let mut probes = 0usize;
            let ok =
                descends_without_link_with(Path::new(anchor), Path::new(candidate), true, |_| {
                    probes += 1;
                    false
                });
            assert!(ok, "equal paths {anchor:?} vs {candidate:?} must match");
            assert_eq!(
                probes, 0,
                "equal paths {anchor:?} vs {candidate:?} must not probe links"
            );
        }
    }

    #[test]
    fn descends_without_link_rejects_component_boundary_and_outside_windows_paths() {
        use std::path::Path;

        for (anchor, candidate, why) in [
            (
                r"\\?\C:\proj",
                "//?/C:/proj_other",
                "sibling sharing prefix",
            ),
            (
                r"\\?\C:\proj\sub",
                "//?/C:/proj/subterfuge/wt",
                "nested sibling sharing prefix",
            ),
            (
                r"\\?\C:\proj",
                "//?/D:/proj/.worktrees/wt",
                "different drive",
            ),
            (
                r"\\?\C:\proj\.worktrees\wt",
                "//?/C:/proj",
                "ancestor shallower than anchor",
            ),
            (r"\\?\C:\", "C:proj", "drive-relative not under drive root"),
            (
                "C:",
                "C:/up/S",
                "bare drive anchor must not match drive-rooted",
            ),
            (
                r"\\?\C:",
                "//?/C:/up/S",
                "verbatim bare drive must not match drive-rooted",
            ),
            (
                "//srv/share",
                "/srv/share",
                "UNC class must not match single-slash rooted class",
            ),
            (
                r"\\?\UNC\srv\share",
                r"\\srv\share",
                "verbatim UNC does not cross-match plain UNC (matches containing_root)",
            ),
            (
                r"\\?\UNC\srv\share\proj",
                r"\\srv\share\proj\wt",
                "verbatim UNC does not cross-match plain UNC child",
            ),
            ("/proj", "proj/wt", "rooted vs relative"),
            ("", "C:/proj", "empty anchor vs drive-rooted"),
            ("", "proj", "empty anchor vs non-empty relative"),
            (
                r"\\?\C:\proj",
                "//?/C:/proj/D:/evil",
                "embedded drive prefix segment",
            ),
            (
                r"\\?\C:\proj",
                "//?/C:/proj/D:evil",
                "embedded drive-relative prefix segment",
            ),
        ] {
            let mut probes = 0usize;
            let ok =
                descends_without_link_with(Path::new(anchor), Path::new(candidate), true, |_| {
                    probes += 1;
                    true
                });
            assert!(!ok, "{why}: {anchor:?} vs {candidate:?} must be refused");
            assert_eq!(probes, 0, "{why}: must refuse before probing any link");
        }
    }

    #[test]
    fn descends_without_link_tracks_dotdot_and_symlinks_on_windows_spellings() {
        use std::path::{Path, PathBuf};

        let anchor = r"\\?\C:\proj";
        let cand_base = "//?/C:/proj";

        // Climb-out at depth zero is refused immediately without probing.
        let mut probed = Vec::new();
        assert!(!descends_without_link_with(
            Path::new(anchor),
            Path::new("//?/C:/proj/../other"),
            true,
            |p| {
                probed.push(p.to_path_buf());
                true
            },
        ));
        assert!(probed.is_empty(), "depth-zero climb-out must not probe");

        // Climb-out after popping back to depth zero is refused.
        probed.clear();
        assert!(!descends_without_link_with(
            Path::new(anchor),
            Path::new("//?/C:/proj/sub/../../other"),
            true,
            |p| {
                probed.push(p.to_path_buf());
                true
            },
        ));
        assert_eq!(probed, vec![PathBuf::from(cand_base).join("sub")]);

        // Safe internal `..` pops the cursor back to candidate's anchor prefix before pushing
        // `.worktrees`.
        probed.clear();
        assert!(descends_without_link_with(
            Path::new(anchor),
            Path::new("//?/C:/proj/sub/../.worktrees/wt"),
            true,
            |p| {
                probed.push(p.to_path_buf());
                true
            },
        ));
        assert_eq!(
            probed,
            vec![
                PathBuf::from(cand_base).join("sub"),
                PathBuf::from(cand_base).join(".worktrees"),
                PathBuf::from(cand_base).join(".worktrees").join("wt"),
            ]
        );

        // Safe internal `..` returning to anchor itself.
        probed.clear();
        assert!(descends_without_link_with(
            Path::new(anchor),
            Path::new("//?/C:/proj/sub/.."),
            true,
            |p| {
                probed.push(p.to_path_buf());
                true
            },
        ));
        assert_eq!(probed, vec![PathBuf::from(cand_base).join("sub")]);

        // A symlink pushed before `..` is refused immediately, before `..` can pop it.
        probed.clear();
        let link_path = PathBuf::from(cand_base).join("link");
        assert!(!descends_without_link_with(
            Path::new(anchor),
            Path::new("//?/C:/proj/link/../.worktrees/wt"),
            true,
            |p| {
                probed.push(p.to_path_buf());
                p != link_path
            },
        ));
        assert_eq!(probed, vec![link_path]);

        // Symlink at intermediate directory stops descent immediately.
        probed.clear();
        let wt_dir = PathBuf::from(cand_base).join(".worktrees");
        assert!(!descends_without_link_with(
            Path::new(anchor),
            Path::new("//?/C:/proj/.worktrees/wt"),
            true,
            |p| {
                probed.push(p.to_path_buf());
                p != wt_dir
            },
        ));
        assert_eq!(probed, vec![wt_dir]);

        // Symlink at leaf candidate itself is refused.
        probed.clear();
        let leaf = PathBuf::from(cand_base).join(".worktrees").join("wt");
        assert!(!descends_without_link_with(
            Path::new(anchor),
            Path::new("//?/C:/proj/.worktrees/wt"),
            true,
            |p| {
                probed.push(p.to_path_buf());
                p != leaf
            },
        ));
        assert_eq!(
            probed,
            vec![PathBuf::from(cand_base).join(".worktrees"), leaf]
        );
    }

    #[cfg(unix)]
    #[test]
    fn descends_without_link_and_door_root_handle_dotdot_and_symlinks_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let main = std::fs::canonicalize(dir.path()).unwrap().join("proj");
        let wt = main.join(".worktrees/wt");
        let sub = main.join("sub");
        std::fs::create_dir_all(main.join(".git")).unwrap();
        std::fs::create_dir_all(wt.join("docs/boxes/d/d")).unwrap();
        std::fs::write(wt.join(".git"), "gitdir: ../../.git/worktrees/wt\n").unwrap();
        std::fs::create_dir_all(&sub).unwrap();
        std::os::unix::fs::symlink(&sub, main.join("link")).unwrap();

        assert_eq!(
            door_root(
                std::slice::from_ref(&main),
                &wt.join("docs/boxes/d/d/2026-11-22-entry.md")
            ),
            Some(wt.clone()),
            "door_root must narrow into a nested worktree reached by plain directories"
        );
        assert!(
            descends_without_link(&main, &main.join("sub/../.worktrees/wt")),
            "plain directory followed by `..` pops cleanly"
        );
        assert!(
            !descends_without_link(&main, &main.join("link/../.worktrees/wt")),
            "symlink followed by `..` must be refused before `..` pops it"
        );
        assert!(
            !descends_without_link(&main, &main.join("missing/../.worktrees/wt")),
            "missing intermediate component must fail closed on symlink_metadata error"
        );
        assert!(
            !descends_without_link(&main, &main.join("../other")),
            "climb-out above anchor must be refused"
        );
    }

    #[cfg(windows)]
    #[test]
    fn door_root_narrows_nested_worktree_across_windows_verbatim_spellings() {
        let dir = tempfile::tempdir().unwrap();
        let main = std::fs::canonicalize(dir.path()).unwrap().join("proj");
        let wt = main.join(".worktrees").join("wt");
        std::fs::create_dir_all(main.join(".git")).unwrap();
        std::fs::create_dir_all(wt.join("docs/boxes/d/d")).unwrap();
        std::fs::write(wt.join(".git"), "gitdir: ../../.git/worktrees/wt\n").unwrap();

        let file = wt.join("docs/boxes/d/d/2026-11-22-entry.md");
        std::fs::write(&file, "entry\n").unwrap();

        // Native verbatim root (`\\?\C:\...`) vs forward-slash verbatim file (`//?/C:/...`).
        let forward_file = std::path::PathBuf::from(crate::util::fs::to_forward_slash(&file));
        let expected_wt_forward = std::path::PathBuf::from(crate::util::fs::to_forward_slash(&wt));
        assert_eq!(
            door_root(std::slice::from_ref(&main), &forward_file),
            Some(expected_wt_forward),
            "door_root must narrow into a nested worktree across \\\\?\\ and //?/ spellings"
        );

        // Native verbatim root (`\\?\C:\...`) vs plain non-verbatim file (`C:\...`).
        let plain_file = crate::util::fs::strip_verbatim(&file).into_owned();
        let expected_wt_plain = crate::util::fs::strip_verbatim(&wt).into_owned();
        assert_eq!(
            door_root(std::slice::from_ref(&main), &plain_file),
            Some(expected_wt_plain),
            "door_root must narrow into a nested worktree across verbatim and plain spellings"
        );
    }
}
