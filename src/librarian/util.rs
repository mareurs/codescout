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
///   it, the write would also leave the TARGET's own catalog row behind its file
///   (`row_behind_file`). The target is addressable under its own id, and that is the route.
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
    let label = crate::librarian::catalog::dual_write::document_label(path);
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
/// create (before the rename or the `create_dir_all`, so the id repair that follows cannot be
/// refused after the file has moved) and [`refuse_catalogued_dir_outside_repo`], the same
/// decision for a directory, serves `doc(move)`'s source and `doc(delete)`. `doc(move)` and
/// `doc(delete)` also name their root with [`managed_base`] rather than the lexical
/// `containing_root`. The verbs therefore ask one question; the test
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
/// The walk keeps a lexical cursor and a depth. A name is pushed and must not be a link. A `..`
/// directly after such a name is an exact pop (the name was a plain directory, so its parent is
/// the cursor's previous value), which keeps `W/Z/../P` the same place as `W/P`; a `..` at depth
/// zero would climb out of the anchor (`P/../Q` merely STARTS with `P`) and is refused. A `..`
/// after a LINK never gets that far: the link is refused when it is pushed, because the link's
/// target, not its spelled parent, is what `..` would climb out of. Refusing every `..` (the
/// first version) let a path with one, below a SHALLOWER anchor, fall back to that anchor and
/// admit a write into a sibling nested repository. (`.` and a doubled separator never appear:
/// `Path::components` drops them, so `P/./docs` and `P//docs` are the plain paths they spell.)
/// When `candidate` IS the anchor there is nothing to descend and it is accepted, even if the
/// anchor was itself reached through a link: that happens when `managed_base` names a link as the
/// confinement root (a project reached through `home/proj -> data/proj`, row C1) and when, with no
/// confinement root, the anchor is the repository a foreign spelling claims (row Y1a).
fn descends_without_link(anchor: &std::path::Path, candidate: &std::path::Path) -> bool {
    let Ok(below) = candidate.strip_prefix(anchor) else {
        return false;
    };
    let mut cur = anchor.to_path_buf();
    let mut depth = 0usize;
    for c in below.components() {
        match c {
            std::path::Component::Normal(_) => {
                cur.push(c);
                depth += 1;
                let is_link = std::fs::symlink_metadata(&cur)
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false);
                if is_link {
                    return false;
                }
            }
            std::path::Component::ParentDir if depth > 0 => {
                cur.pop();
                depth -= 1;
            }
            _ => return false,
        }
    }
    true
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

/// SQL predicate (text, with bound parameters) matching a path column that IS `root` or lies
/// under it, by exact comparison: `(col = ?root OR substr(col, 1, length(?prefix)) = ?prefix)`
/// where the caller binds `root` to the root's path and `prefix` to `root + "/"`.
///
/// Not `LIKE`. SQLite's `LIKE` ignores ASCII case, treats `_` and `%` in the pattern as
/// wildcards, and the escaping that cures the second does nothing for the first: `b/my_app`
/// matched the rows of `b/MY_APP`, and a path containing `'` needs the parameter left UNquoted.
/// Equality and `substr` are byte-exact for the characters the stored path holds and take every
/// metacharacter literally, so a sibling can never be "under" the root. `col` and the two
/// parameter placeholders are SQL text the CALLER supplies (a column name and `?N`); never
/// interpolate a user string into them.
pub(crate) fn path_at_or_under_sql(col: &str, root_param: &str, prefix_param: &str) -> String {
    format!("({col} = {root_param} OR substr({col}, 1, length({prefix_param})) = {prefix_param})")
}

/// The two values [`path_at_or_under_sql`] binds for `root` (a forward-slash path as the catalog
/// stores it): the root without a trailing separator, and that plus exactly one `/`. A caller that
/// passed `/gone/x/` used to bind the prefix `/gone/x//`, which no row matches, so the prune and its
/// dry run reported zero rows without saying why. `/` alone yields `("", "/")`: every absolute row
/// is under it, and the empty root matches none by equality.
pub(crate) fn root_and_prefix(root: &str) -> (String, String) {
    let trimmed = root.trim_end_matches('/');
    (trimmed.to_string(), format!("{trimmed}/"))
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
                    crate::librarian::catalog::dual_write::document_label(path)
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

/// Where the relative symlink target `target` lands when the link sits in directory `dir`:
/// `dir` resolved as far as it exists ([`resolve_through_existing_ancestor`]), then the target's
/// components applied lexically (`..` pops, a name pushes). The result is a comparison key, not a
/// path to open: two directories that give the SAME key reach the same file through the same
/// relative target, which is what a move that cannot retarget a link needs to know. `dir` may not
/// exist yet (the destination of a move, before its directories are created); the components below
/// the deepest existing ancestor are plain names, so popping them is exact.
pub(crate) fn link_target_landing(
    dir: &std::path::Path,
    target: &std::path::Path,
) -> std::path::PathBuf {
    use std::path::Component;
    let mut out = resolve_through_existing_ancestor(dir);
    for c in target.components() {
        match c {
            Component::Normal(n) => out.push(n),
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            // A rooted or prefixed target is absolute and never reaches here for a relative link.
            Component::RootDir | Component::Prefix(_) => return target.to_path_buf(),
        }
    }
    out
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

/// Build the SQL `LIKE … ESCAPE` predicate tail that matches a path column
/// **strictly under** `root_expr` — i.e. a proper descendant, never the root
/// itself. Compose it as `format!("… WHERE abs_path = ?1 OR abs_path {}",
/// descendant_path_like("?1"))`.
///
/// This is the SQL-side twin of [`escape_like_pattern`], and exists for the
/// case that one cannot serve: when the value carrying the wildcards is a
/// per-row **column** rather than a value already held in Rust
/// (`catalog::worktree::covering_conn` escapes `worktree_root`), the escaping
/// has to happen inside the query. Bound-parameter callers use it too, so the
/// predicate has exactly one spelling in the tree.
///
/// The escaping is not optional and the order matters — backslash first, then
/// `%`, then `_`. Without it a root like `.worktrees/fix_1` has its `_` read
/// as a single-character wildcard and false-matches an unrelated sibling such
/// as `.worktrees/fixe1`.
///
/// `root_expr` is SQL **text**, not a value: pass a placeholder (`"?1"`) or a
/// column name. Never interpolate a user string here — that is what the
/// placeholder is for.
pub(crate) fn descendant_path_like(root_expr: &str) -> String {
    format!(
        "LIKE REPLACE(REPLACE(REPLACE({root_expr}, '\\', '\\\\'), '%', '\\%'), '_', '\\_') \
         || '/%' ESCAPE '\\'"
    )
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

    /// Rows as the catalog stores a Windows path (`//?/C:/...`), a root with every LIKE hazard in
    /// it, and siblings that differ in case, in a wildcard position and by a longer name: only the
    /// root itself and its descendants match.
    #[test]
    fn path_at_or_under_sql_is_exact_for_windows_shaped_paths() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE t (p TEXT);").unwrap();
        let root = "//?/C:/Users/Dev/My_App's%x";
        for p in [
            root.to_string(),
            format!("{root}/docs/a.md"),
            "//?/C:/Users/Dev/MY_APP's%x/docs/a.md".to_string(),
            "//?/c:/Users/Dev/My_App's%x/docs/a.md".to_string(),
            "//?/C:/Users/Dev/MyXApp's%x/docs/a.md".to_string(),
            format!("{root}-other/docs/a.md"),
            format!("{root}x/docs/a.md"),
        ] {
            conn.execute("INSERT INTO t VALUES (?1)", [p]).unwrap();
        }
        let prefix = format!("{root}/");
        let sql = format!(
            "SELECT p FROM t WHERE {} ORDER BY p",
            path_at_or_under_sql("p", "?1", "?2")
        );

        let got: Vec<String> = conn
            .prepare(&sql)
            .unwrap()
            .query_map([root, prefix.as_str()], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();

        assert_eq!(got, vec![root.to_string(), format!("{root}/docs/a.md")]);
    }

    /// `length()` counts CHARACTERS and so does `substr`; a byte count (`length(CAST(.. AS BLOB))`)
    /// would cut a multi-byte root's descendants short and match none of them. Case folding must
    /// not reach a non-ASCII sibling either (`É_APP` against `é_app`).
    #[test]
    fn path_at_or_under_sql_counts_characters_for_a_non_ascii_root() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE t (p TEXT);").unwrap();
        for p in [
            "/tmp/é_app",
            "/tmp/é_app/docs/a.md",
            "/tmp/é_appX/docs/a.md",
            "/tmp/É_APP/docs/a.md",
            "/tmp/éXapp/docs/a.md",
        ] {
            conn.execute("INSERT INTO t VALUES (?1)", [p]).unwrap();
        }
        let (root, prefix) = root_and_prefix("/tmp/é_app");
        let sql = format!(
            "SELECT p FROM t WHERE {} ORDER BY p",
            path_at_or_under_sql("p", "?1", "?2")
        );

        let got: Vec<String> = conn
            .prepare(&sql)
            .unwrap()
            .query_map([&root, &prefix], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();

        assert_eq!(got, vec!["/tmp/é_app", "/tmp/é_app/docs/a.md"]);
    }

    /// `/gone/x/` bound the prefix `/gone/x//` and matched nothing; a bare `/` must still match
    /// every absolute row by prefix.
    #[test]
    fn root_and_prefix_normalizes_one_trailing_separator() {
        assert_eq!(
            root_and_prefix("/gone/x"),
            ("/gone/x".into(), "/gone/x/".into())
        );
        assert_eq!(
            root_and_prefix("/gone/x/"),
            ("/gone/x".into(), "/gone/x/".into())
        );
        assert_eq!(
            root_and_prefix("/gone/x//"),
            ("/gone/x".into(), "/gone/x/".into())
        );
        assert_eq!(root_and_prefix("/"), (String::new(), "/".into()));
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
    /// The SQL-side haystack-escaping form uses SQL string literals, not this
    /// Rust `.replace` signature, so it never false-matches here — it has its
    /// own gate, `sql_descendant_like_is_not_inlined_outside_helper`, which is
    /// where that half of the law is enforced.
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

    /// DRY gate, SQL half: the nested triple-`REPLACE` that escapes a path
    /// value *inside a query* must appear exactly once in the tree — inside
    /// `descendant_path_like`.
    ///
    /// This is the sibling of `like_escape_idiom_is_not_inlined_outside_helper`
    /// and exists because that one cannot see this form: it greps for a Rust
    /// `.replace` call signature, while this idiom is SQL text. One law with
    /// two spellings needs two gates, or the unguarded spelling is the one that
    /// drifts. Before this gate the SQL form sat verbatim at four sites
    /// (`merge_worktree.rs` twice, `catalog/worktree.rs`, `tools/worktree.rs`)
    /// held together only by comments saying "mirrors" — a co-change contract
    /// enforced by prose, which is strictly worse than compiler-visible
    /// duplication because it proves someone knew and supplies no mechanism.
    ///
    /// The needle is assembled character-wise so this test's own source does
    /// not match it.
    #[test]
    fn sql_descendant_like_is_not_inlined_outside_helper() {
        let needle: String = [
            'R', 'E', 'P', 'L', 'A', 'C', 'E', '(', 'R', 'E', 'P', 'L', 'A', 'C', 'E', '(', 'R',
            'E', 'P', 'L', 'A', 'C', 'E', '(',
        ]
        .into_iter()
        .collect();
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
            "the SQL descendant-LIKE idiom must appear only inside \
             descendant_path_like; route new call sites through \
             crate::librarian::util::descendant_path_like instead of \
             re-inlining the REPLACE nest by hand — found: {hits:?}"
        );
    }

    #[test]
    fn descendant_path_like_escapes_all_three_characters() {
        let sql = descendant_path_like("?1");
        // Backslash first, then percent, then underscore — order matters, or
        // the escapes introduced by an earlier step get re-escaped by a later
        // one.
        let backslash = sql.find(r"'\', '\\'").expect("backslash step present");
        let percent = sql.find(r"'%', '\%'").expect("percent step present");
        let underscore = sql.find(r"'_', '\_'").expect("underscore step present");
        assert!(
            backslash < percent && percent < underscore,
            "escape steps must run backslash -> percent -> underscore: {sql}"
        );
    }

    #[test]
    fn descendant_path_like_matches_strict_descendants_only() {
        let sql = descendant_path_like("?1");
        assert!(
            sql.contains("|| '/%'"),
            "must anchor on a trailing separator so the root itself is NOT \
             matched and a sibling prefix cannot match: {sql}"
        );
        assert!(
            sql.trim_end().ends_with(r"ESCAPE '\'"),
            "the ESCAPE clause is what makes the REPLACE escaping mean \
             anything; without it the backslashes are literal: {sql}"
        );
    }

    #[test]
    fn descendant_path_like_interpolates_the_operand_it_is_given() {
        // The operand is SQL text — a placeholder at three call sites, a bare
        // COLUMN NAME at catalog::worktree::covering_conn. That second case is
        // the whole reason this helper exists alongside escape_like_pattern.
        assert!(descendant_path_like("?2").contains("REPLACE(?2,"));
        assert!(descendant_path_like("worktree_root").contains("REPLACE(worktree_root,"));
    }

    /// Characterization test for the SD-2 extraction: pins the EXACT SQL text
    /// the four former inline sites carried, so the refactor is provably
    /// behaviour-preserving rather than merely plausible. Whitespace included —
    /// a stray line-continuation in the helper's `format!` would change the
    /// query string even though SQL tolerates it, and this is the assertion
    /// that would catch it.
    ///
    /// If a future change to the predicate is INTENDED, update this literal in
    /// the same commit and say why. It is a snapshot, not a law.
    #[test]
    fn descendant_path_like_reproduces_the_pre_extraction_sql_exactly() {
        // `r` is interpolated rather than written inline so this expected
        // string does not itself contain the contiguous needle that
        // `sql_descendant_like_is_not_inlined_outside_helper` greps for. It
        // did on the first draft, and that gate caught it — which is the
        // behaviour we want from it.
        let r = "REPLACE";
        assert_eq!(
            descendant_path_like("?1"),
            format!(r"LIKE {r}({r}({r}(?1, '\', '\\'), '%', '\%'), '_', '\_') || '/%' ESCAPE '\'")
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

    /// `augmentation_sidecar::write` and `repo_name::write` create their file through the door.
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
}
