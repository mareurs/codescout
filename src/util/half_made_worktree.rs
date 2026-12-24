//! A folder below `.worktrees/` that is not a worktree.
//!
//! `git worktree add` that dies half way can leave its folder with files in it and no working link
//! to the repository. A program started there finds the MAIN checkout above it (cargo by
//! `Cargo.toml`, git by `.git` when the folder has none) and reads, builds or changes that one,
//! with no sign of it.

use std::path::{Path, PathBuf};

/// The half-made worktree that `dir` is or lies in, or `None`.
///
/// Read below a worktree folder of a checkout (`<checkout>/.worktrees/`,
/// `<checkout>/.claude/worktrees/`) and nowhere else: there a folder with no link is a mistake, and
/// anywhere else it is an ordinary folder. The answer refuses a command, so doubt says `None`: a
/// link that cannot be read, one whose admin folder this checkout still has under another path (the
/// checkout was moved or mounted; `git worktree repair` mends it), and a folder that groups
/// worktrees (`.worktrees/feature/` of `.worktrees/feature/x`).
pub(crate) fn half_made_worktree(dir: &Path) -> Option<PathBuf> {
    let (container, checkout) = dir
        .ancestors()
        .skip(1)
        .find_map(|a| checkout_of(a).map(|c| (a, c)))?;
    let below: Vec<&Path> = dir.ancestors().take_while(|a| *a != container).collect();
    if let Some(linked) = below.iter().find(|a| a.join(".git").exists()) {
        return link_is_dead(linked, checkout).then(|| linked.to_path_buf());
    }
    // Outermost first, so the whole folder is named and not the subfolder the command starts in.
    let half = below.iter().rev().find(|a| !holds_a_link(a, 3))?;
    Some(half.to_path_buf())
}

/// The checkout of `<checkout>/.worktrees` or `<checkout>/.claude/worktrees`, when it has a `.git`.
fn checkout_of(container: &Path) -> Option<&Path> {
    let named = |d: &Path, name: &str| d.file_name().is_some_and(|n| n == name);
    let parent = container.parent()?;
    let checkout = if named(container, ".worktrees") {
        parent
    } else if named(container, "worktrees") && named(parent, ".claude") {
        parent.parent()?
    } else {
        return None;
    };
    checkout.join(".git").exists().then_some(checkout)
}

/// The `.git` file of `worktree` names an admin folder that is gone, there and in `checkout`.
fn link_is_dead(worktree: &Path, checkout: &Path) -> bool {
    let Some(pointer) = crate::util::fs::read_git_pointer(&worktree.join(".git")) else {
        return false;
    };
    let Some(gitdir) = pointer.lines().find_map(|l| l.strip_prefix("gitdir:")) else {
        return false;
    };
    let admin = worktree.join(gitdir.trim());
    let Some(name) = admin.file_name() else {
        return false;
    };
    let gone = |p: &Path| matches!(p.try_exists(), Ok(false));
    gone(&admin) && gone(&checkout.join(".git/worktrees").join(name))
}

/// A folder at most `depth` levels below `dir` has a `.git`.
fn holds_a_link(dir: &Path, depth: usize) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    depth > 0
        && entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .any(|e| e.path().join(".git").exists() || holds_a_link(&e.path(), depth - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A checkout with one good worktree, `.worktrees/good`.
    fn checkout() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        link(&root, ".worktrees/good", true);
        (tmp, root)
    }

    /// Make `<root>/<at>` a linked worktree, with or without the admin folder its link names.
    fn link(root: &Path, at: &str, alive: bool) {
        let name = at.rsplit('/').next().unwrap();
        let admin = root.join(".git/worktrees").join(name);
        std::fs::create_dir_all(root.join(at).join("src")).unwrap();
        std::fs::create_dir_all(root.join(".git/worktrees")).unwrap();
        if alive {
            std::fs::create_dir_all(&admin).unwrap();
        }
        point(&root.join(at), &admin.display().to_string());
    }

    fn point(worktree: &Path, gitdir: &str) {
        std::fs::write(worktree.join(".git"), format!("gitdir: {gitdir}\n")).unwrap();
    }

    #[test]
    fn a_folder_with_files_and_no_link_is_half_made_at_any_depth_in_it() {
        let (_tmp, root) = checkout();
        for container in [".worktrees", ".claude/worktrees"] {
            let half = root.join(container).join("half");
            std::fs::create_dir_all(half.join("src/deep")).unwrap();
            assert_eq!(half_made_worktree(&half), Some(half.clone()));
            assert_eq!(half_made_worktree(&half.join("src/deep")), Some(half));
        }
    }

    #[test]
    fn a_link_to_an_admin_folder_that_is_gone_is_half_made() {
        let (_tmp, root) = checkout();
        link(&root, ".worktrees/dead", false);
        let dead = root.join(".worktrees/dead");
        assert_eq!(half_made_worktree(&dead.join("src")), Some(dead));
    }

    /// The links of a moved or mounted checkout name the old path. The worktrees hold real work.
    #[test]
    fn a_worktree_of_a_moved_checkout_is_not_half_made() {
        let (_tmp, root) = checkout();
        let good = root.join(".worktrees/good");
        point(&good, "/where/it/was/.git/worktrees/good");
        assert_eq!(half_made_worktree(&good.join("src")), None);
    }

    #[test]
    fn a_good_worktree_the_checkout_and_the_container_are_not() {
        let (_tmp, root) = checkout();
        std::fs::create_dir_all(root.join("src")).unwrap();
        for ok in [
            ".worktrees/good",
            ".worktrees/good/src",
            ".worktrees",
            "src",
        ] {
            assert_eq!(half_made_worktree(&root.join(ok)), None, "{ok}");
        }
        assert_eq!(half_made_worktree(&root), None);
    }

    #[test]
    fn a_relative_link_is_read_from_the_worktree() {
        let (_tmp, root) = checkout();
        let good = root.join(".worktrees/good");
        point(&good, "../../.git/worktrees/good");
        assert_eq!(half_made_worktree(&good), None);
        point(&good, "../../.git/worktrees/gone");
        assert_eq!(half_made_worktree(&good), Some(good));
    }

    /// `git worktree add .worktrees/user/feat/x`: neither group is refused, and the folder named for
    /// a half-made member is never one that holds a good worktree.
    #[test]
    fn a_group_folder_is_not_half_made_and_is_not_named_for_a_half_made_member() {
        let (_tmp, root) = checkout();
        link(&root, ".worktrees/user/feat/fine", true);
        let half = root.join(".worktrees/user/feat/half");
        std::fs::create_dir_all(half.join("src")).unwrap();
        for ok in ["user", "user/feat", "user/feat/fine", "user/feat/fine/src"] {
            assert_eq!(
                half_made_worktree(&root.join(".worktrees").join(ok)),
                None,
                "{ok}"
            );
        }
        assert_eq!(half_made_worktree(&half.join("src")), Some(half));
    }

    #[test]
    fn a_clone_in_the_container_and_a_worktrees_folder_of_no_checkout_are_left_alone() {
        let (_tmp, root) = checkout();
        std::fs::create_dir_all(root.join(".worktrees/clone/.git")).unwrap();
        assert_eq!(half_made_worktree(&root.join(".worktrees/clone")), None);
        // `worktrees` counts only below `.claude`, and only in a checkout.
        std::fs::create_dir_all(root.join("docs/worktrees/x")).unwrap();
        assert_eq!(half_made_worktree(&root.join("docs/worktrees/x")), None);
        let plain = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(plain.path().join(".worktrees/x")).unwrap();
        assert_eq!(half_made_worktree(&plain.path().join(".worktrees/x")), None);
    }
}
