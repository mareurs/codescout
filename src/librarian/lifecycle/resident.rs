//! The resident root: a directory outside every checkout, shared by the main checkout and its
//! linked worktrees, that holds per-session scratch. The rule is that of
//! `scripts/resident-scratch.sh`; `tests/resident_root_matches_script.rs` holds the two together.
//!
//! Nothing here creates a directory, and nothing here mutates the process environment: the
//! environment is read once, in [`resident_repo_root`], and the rest takes the root as an argument.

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
    Ok(resident_repo_root(start)?.join("boxes"))
}

/// `<scratch_boxes_dir>/<session_id>`. Refuses an id that is empty, holds `/` or `\`, or starts
/// with `.`, because the id is one path component and must not escape or hide.
pub fn scratch_dir(start: &Path, session_id: &str) -> Result<PathBuf, String> {
    check_session_id(session_id)?;
    Ok(scratch_boxes_dir(start)?.join(session_id))
}

fn check_session_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.contains('/') || id.contains('\\') || id.starts_with('.') {
        return Err(format!(
            "session id '{id}' is not one plain path component; use an id without '/', '\\' or a leading '.'"
        ));
    }
    Ok(())
}

fn default_root() -> Result<PathBuf, String> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    if let Some(root) = set("CODESCOUT_RESIDENT_ROOT") {
        return Ok(PathBuf::from(root));
    }
    let cache = match set("XDG_CACHE_HOME") {
        Some(x) => PathBuf::from(x),
        None => match set("HOME") {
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
    let common = PathBuf::from(
        git(
            start,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )
        .map_err(|_| "git cannot name the common directory; use git 2.31 or newer".to_string())?,
    );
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

/// Trimmed stdout of `git -C <dir> <args>`, with the repository-selecting environment removed.
fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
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
        let s = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .status()
            .unwrap();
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
        let sneaky = tmp.path().join("main/a/../../main/x");
        assert!(resident_repo_root_under(&main, &sneaky).is_err());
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
            assert!(scratch_dir(&main, id).is_err(), "{id:?}");
        }
    }

    #[test]
    fn a_plain_session_id_is_accepted_by_the_check() {
        assert!(check_session_id("abc-123_x.y").is_ok());
    }
}
