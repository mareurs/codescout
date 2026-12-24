//! The resident root: a directory outside every checkout, shared by the main checkout and its
//! linked worktrees, that holds per-session scratch. The rule is that of
//! `scripts/resident-scratch.sh`; `tests/resident_root_matches_script.rs` holds the two together.
//!
//! Nothing here creates a directory, and nothing here mutates the process environment: the
//! environment is read once, in [`resident_repo_root`], and the rest takes the root as an argument.

use crate::util::git_env::GIT_REDIRECTING_ENV;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// The log a sweep of expired scratch folders appends to, inside [`scratch_boxes_dir`].
pub const EXPIRED_LOG: &str = "expired.log";

/// `<root>/<repo>` for the checkout that holds `start`. `<root>` is `$CODESCOUT_RESIDENT_ROOT`,
/// else `${XDG_CACHE_HOME:-$HOME/.cache}/codescout-resident`. Does not create it.
pub fn resident_repo_root(start: &Path) -> Result<PathBuf, String> {
    resident_repo_root_under(start, &default_root()?)
}

/// `<resident_repo_root>/boxes`: the folder whose children are the scratch boxes of sessions.
pub fn scratch_boxes_dir(start: &Path) -> Result<PathBuf, String> {
    scratch_boxes_dir_under(start, &default_root()?)
}

/// [`scratch_boxes_dir`] with the root given.
pub fn scratch_boxes_dir_under(start: &Path, root: &Path) -> Result<PathBuf, String> {
    Ok(resident_repo_root_under(start, root)?.join("boxes"))
}

/// `<scratch_boxes_dir>/<session_id>`. Refuses an id that [`check_session_id`] refuses, because the
/// id is one path component and must not escape or hide.
pub fn scratch_dir(start: &Path, session_id: &str) -> Result<PathBuf, String> {
    scratch_dir_under(start, &default_root()?, session_id)
}

/// [`scratch_dir`] with the root given.
pub fn scratch_dir_under(start: &Path, root: &Path, session_id: &str) -> Result<PathBuf, String> {
    check_session_id(session_id)?;
    Ok(scratch_boxes_dir_under(start, root)?.join(session_id))
}

/// Whether `id` can name a scratch folder: one plain path component that does not hide, holds no
/// control character, and is not [`EXPIRED_LOG`].
pub fn check_session_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.contains('/') || id.contains('\\') || id.starts_with('.') {
        return Err(format!(
            "session id {id:?} is not one plain path component; use an id without '/', '\\' or a leading '.'"
        ));
    }
    if id.chars().any(char::is_control) {
        return Err(format!(
            "session id {id:?} holds a control character; use an id of printable characters"
        ));
    }
    if id == EXPIRED_LOG {
        return Err(format!(
            "session id {id:?} is the name of the log of expired scratch boxes; use another id"
        ));
    }
    Ok(())
}

fn default_root() -> Result<PathBuf, String> {
    default_root_from(
        std::env::var_os("CODESCOUT_RESIDENT_ROOT").as_deref(),
        std::env::var_os("XDG_CACHE_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
    )
}

/// The root from the three variables, as the script reads them; an empty value counts as unset.
fn default_root_from(
    resident: Option<&OsStr>,
    xdg: Option<&OsStr>,
    home: Option<&OsStr>,
) -> Result<PathBuf, String> {
    fn set(v: Option<&OsStr>) -> Option<&OsStr> {
        v.filter(|v| !v.is_empty())
    }
    if let Some(root) = set(resident) {
        return Ok(PathBuf::from(root));
    }
    let cache = match set(xdg) {
        Some(x) => PathBuf::from(x),
        None => match set(home) {
            Some(h) => PathBuf::from(h).join(".cache"),
            None => return Err(
                "HOME is not set; set CODESCOUT_RESIDENT_ROOT to a directory outside the checkout"
                    .into(),
            ),
        },
    };
    Ok(cache.join("codescout-resident"))
}

/// [`resident_repo_root`] with the root given: `<root>/<repo>`, refused when `root` lies inside
/// the main checkout or the checkout that holds `start`.
pub fn resident_repo_root_under(start: &Path, root: &Path) -> Result<PathBuf, String> {
    let toplevel = PathBuf::from(git(start, &["rev-parse", "--show-toplevel"]).map_err(|_| {
        format!(
            "'{}' is not inside a git checkout; run from a checkout",
            start.display()
        )
    })?);
    let common = common_dir(start)?;
    let main = if common.file_name().is_some_and(|n| n == ".git") {
        common.parent().unwrap_or(&common).to_path_buf()
    } else {
        common
    };
    let repo = main
        .file_name()
        .ok_or_else(|| {
            format!(
                "the main checkout '{}' has no name; run from a named checkout",
                main.display()
            )
        })?
        .to_owned();

    let resolved_root = resolve(root);
    for checkout in [&main, &toplevel] {
        let resolved = resolve(checkout);
        if resolved_root.starts_with(&resolved) {
            return Err(format!(
                "the scratch root '{}' is inside the checkout '{}'; set CODESCOUT_RESIDENT_ROOT to a directory outside it",
                resolved_root.display(),
                resolved.display()
            ));
        }
    }
    Ok(resolved_root.join(repo))
}

/// The absolute git common directory of the checkout that holds `start`: the one value the main
/// checkout and its linked worktrees share.
fn common_dir(start: &Path) -> Result<PathBuf, String> {
    git(
        start,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .map(PathBuf::from)
    .map_err(|_| "git cannot name the common directory; use git 2.31 or newer".to_string())
}

/// Which repository the checkout that holds `start` belongs to: its git common directory, resolved
/// as the resident root resolves paths. The scratch folder is keyed by the checkout's folder name,
/// so two repositories of one name share it; this value tells their boxes apart.
pub fn checkout_id(start: &Path) -> Result<String, String> {
    Ok(resolve(&common_dir(start)?).display().to_string())
}

/// `<resident_repo_root>/overlay.db`: the repo-wide liveness-filtered live session overlay.
/// Does not create the directory or database file.
pub fn overlay_db(start: &Path) -> Result<PathBuf, String> {
    overlay_db_under(start, &default_root()?)
}

/// [`overlay_db`] with the resident root given.
pub fn overlay_db_under(start: &Path, root: &Path) -> Result<PathBuf, String> {
    Ok(resident_repo_root_under(start, root)?.join("overlay.db"))
}

/// Canonicalized top-level working-tree directory (`git rev-parse --show-toplevel`) for `start`.
/// Distinguishes the main checkout from each linked git worktree while sharing [`checkout_id`].
pub fn worktree_root(start: &Path) -> Result<String, String> {
    let toplevel = git(start, &["rev-parse", "--show-toplevel"]).map_err(|_| {
        format!(
            "'{}' is not inside a git checkout; run from a checkout",
            start.display()
        )
    })?;
    Ok(resolve(Path::new(&toplevel)).display().to_string())
}

/// Prefix marking Codex batch thread session identifiers (outside legacy owner grammar and safe as
/// a filename on Windows).
pub const CODEX_BATCH_PREFIX: &str = "_codex-";

/// Strip [`CODEX_BATCH_PREFIX`] from a Codex batch owner identifier, returning the raw thread ID.
pub fn codex_session_root(owner: &str) -> Option<&str> {
    owner.strip_prefix(CODEX_BATCH_PREFIX)
}

/// Short human-readable owner label for CLI views and double-take refusal messages.
pub fn short_session_label(owner: &str) -> String {
    if let Some(root) = codex_session_root(owner) {
        format!("codex:{}", root.chars().take(8).collect::<String>())
    } else {
        owner.chars().take(8).collect()
    }
}

/// `realpath -m`: canonicalise the longest existing prefix, then join the rest, resolving `.` and
/// `..` lexically.
fn resolve(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut existing = PathBuf::new();
    let mut rest: Vec<Component> = Vec::new();
    let comps: Vec<Component> = abs.components().collect();
    let mut split = comps.len();
    while split > 0 {
        let prefix: PathBuf = comps[..split].iter().collect();
        if let Ok(c) = prefix.canonicalize() {
            existing = c;
            rest = comps[split..].to_vec();
            break;
        }
        split -= 1;
    }
    for c in rest {
        match c {
            Component::ParentDir => {
                existing.pop();
            }
            Component::CurDir => {}
            other => existing.push(other.as_os_str()),
        }
    }
    existing
}

/// `git -C <dir>` with every variable removed that makes git act on another repository.
fn git_command(dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir);
    for v in GIT_REDIRECTING_ENV {
        cmd.env_remove(v);
    }
    cmd
}

/// Trimmed stdout of `git -C <dir> <args>`, with the repository-selecting environment removed.
fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = git_command(dir)
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(dir: &Path, args: &[&str]) {
        let s = git_command(dir).args(args).status().unwrap();
        assert!(s.success(), "git {args:?}");
    }

    fn repo(parent: &Path, name: &str) -> PathBuf {
        let dir = parent.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        run(&dir, &["init", "-q"]);
        run(&dir, &["config", "user.email", "t@t"]);
        run(&dir, &["config", "user.name", "t"]);
        run(&dir, &["commit", "-q", "--allow-empty", "-m", "i"]);
        dir.canonicalize().unwrap()
    }

    #[test]
    fn the_root_follows_the_given_root_and_names_the_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let main = repo(tmp.path(), "main");
        let root = tmp.path().join("r");
        let got = resident_repo_root_under(&main, &root).unwrap();
        assert_eq!(got, tmp.path().canonicalize().unwrap().join("r/main"));
        assert!(!got.exists(), "must not create the directory");
    }

    #[test]
    fn a_linked_worktree_shares_the_main_checkouts_root() {
        let tmp = tempfile::tempdir().unwrap();
        let main = repo(tmp.path(), "main");
        let wt = tmp.path().join("wt");
        run(&main, &["worktree", "add", "-q", wt.to_str().unwrap()]);
        let root = tmp.path().join("r");
        assert_eq!(
            resident_repo_root_under(&wt, &root).unwrap(),
            resident_repo_root_under(&main, &root).unwrap()
        );
    }

    #[test]
    fn a_root_inside_the_checkout_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let main = repo(tmp.path(), "main");
        let err = resident_repo_root_under(&main, &main.join("x")).unwrap_err();
        assert!(err.contains("inside the checkout"), "{err}");
        assert!(!err.contains('\n'));
        let wt = tmp.path().join("wt");
        run(&main, &["worktree", "add", "-q", wt.to_str().unwrap()]);
        let err = resident_repo_root_under(&wt, &wt.join("y")).unwrap_err();
        assert!(err.contains("inside the checkout"), "{err}");
        let err = resident_repo_root_under(&wt, &main.join("z")).unwrap_err();
        assert!(err.contains("inside the checkout"), "{err}");
    }

    #[test]
    fn a_dotdot_cannot_hide_a_root_inside_the_checkout() {
        let tmp = tempfile::tempdir().unwrap();
        let main = repo(tmp.path(), "main");
        // `nope` does not exist, so only a correct `..` resolution lands inside `main`.
        let sneaky = tmp.path().join("nope/../main/x");
        let err = resident_repo_root_under(&main, &sneaky).unwrap_err();
        assert!(err.contains("inside the checkout"), "{err}");
    }

    #[test]
    fn the_git_command_removes_every_redirecting_variable() {
        let cmd = git_command(Path::new("."));
        let envs: Vec<_> = cmd.get_envs().collect();
        for v in GIT_REDIRECTING_ENV {
            assert!(
                envs.iter()
                    .any(|(k, val)| *k == OsStr::new(v) && val.is_none()),
                "{v} is not removed"
            );
        }
    }

    #[test]
    fn the_success_paths_join_boxes_and_the_session_id() {
        let tmp = tempfile::tempdir().unwrap();
        let main = repo(tmp.path(), "main");
        let root = tmp.path().join("r");
        let repo_root = resident_repo_root_under(&main, &root).unwrap();
        assert_eq!(
            scratch_boxes_dir_under(&main, &root).unwrap(),
            repo_root.join("boxes")
        );
        assert_eq!(
            scratch_dir_under(&main, &root, "abc").unwrap(),
            repo_root.join("boxes").join("abc")
        );
    }

    #[test]
    fn the_root_variables_win_in_order_and_empty_is_unset() {
        fn o(s: &str) -> Option<&OsStr> {
            Some(OsStr::new(s))
        }
        fn got(r: Option<&OsStr>, x: Option<&OsStr>, h: Option<&OsStr>) -> PathBuf {
            default_root_from(r, x, h).unwrap()
        }
        assert_eq!(got(o("/a"), o("/x"), o("/h")), PathBuf::from("/a"));
        assert_eq!(
            got(None, o("/x"), o("/h")),
            PathBuf::from("/x/codescout-resident")
        );
        assert_eq!(
            got(None, None, o("/h")),
            PathBuf::from("/h/.cache/codescout-resident")
        );
        assert_eq!(
            got(o(""), o(""), o("/h")),
            PathBuf::from("/h/.cache/codescout-resident")
        );
        let err = default_root_from(None, o(""), o("")).unwrap_err();
        assert!(err.contains("HOME is not set; set "), "{err}");
    }

    #[test]
    fn outside_a_checkout_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let err = resident_repo_root_under(tmp.path(), &tmp.path().join("r")).unwrap_err();
        assert!(err.contains("not inside a git checkout"), "{err}");
    }

    #[test]
    fn an_unsafe_session_id_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let main = repo(tmp.path(), "main");
        for id in ["", "a/b", "..", ".x", "a\\b"] {
            let err = scratch_dir_under(&main, &tmp.path().join("r"), id).unwrap_err();
            assert!(err.contains("session id"), "{id:?}: {err}");
        }
    }

    #[test]
    fn a_plain_session_id_is_accepted_by_the_check() {
        assert!(check_session_id("abc-123_x.y").is_ok());
    }

    // mutation: drop the EXPIRED_LOG comparison; a session could then make its box where the log is.
    #[test]
    fn the_name_of_the_expired_log_is_refused_as_a_session_id() {
        let err = check_session_id(EXPIRED_LOG).unwrap_err();
        assert!(err.contains("session id"), "{err}");
        assert!(err.contains(EXPIRED_LOG), "{err}");
        assert!(err.contains("; "), "a reason and a next step: {err}");
    }

    // mutation: drop the control-character check; a newline would split a line of expired.log.
    #[test]
    fn a_session_id_with_a_control_character_is_refused() {
        for id in ["a\nb", "a\tb", "a\rb", "a\u{7f}b", "\u{1b}[31m"] {
            let err = check_session_id(id).unwrap_err();
            assert!(err.contains("session id"), "{id:?}: {err}");
            assert!(
                !err.contains('\n') && !err.contains('\t'),
                "one line: {err:?}"
            );
        }
    }
}
