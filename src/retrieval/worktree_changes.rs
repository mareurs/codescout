//! The approximate set of paths a linked worktree changed since the commit main's index was
//! built from.
//!
//! `semantic_search` in a worktree that has no delta index serves main's index and excludes
//! these paths, so a file the worktree edited never shows main's older content. The set is
//! approximate: main's index may have been built from a dirty tree, and `dirty_paths`
//! (`drift.rs`) is the exact, content-hash based answer that needs a delta index.

use crate::retrieval::index_state::read_index_state;
use std::collections::BTreeSet;
use std::path::Path;

/// Above this many changed paths the exclusion list is not worth shipping with every query,
/// and main's results are mostly stale anyway.
// cap-class: NOT_A_CAP — bounds the exclusion list sent with a query; above it the caller falls back to the no-index hint, so no result is shortened and nothing is presented as complete
pub const MAX_APPROX_EXCLUDED: usize = 500;

/// Paths (repo-relative, `/`-separated, sorted) that differ between the worktree's working
/// tree and the commit recorded in main's index sidecar. A rename lists both paths. `None`
/// when the commit is unknown or unreadable, git fails, or the set exceeds
/// [`MAX_APPROX_EXCLUDED`].
pub fn approximate_changed_paths(main_repo: &Path, worktree_root: &Path) -> Option<Vec<String>> {
    let commit_id = read_index_state(main_repo)?.last_indexed_commit;
    if commit_id.is_empty() {
        return None;
    }
    let repo = git2::Repository::discover(worktree_root).ok()?;
    let tree = repo
        .find_commit(git2::Oid::from_str(&commit_id).ok()?)
        .ok()?
        .tree()
        .ok()?;
    // No `find_similar`: a rename stays a delete plus an add, so both paths are listed.
    let mut opts = git2::DiffOptions::new();
    opts.include_untracked(true).recurse_untracked_dirs(true);
    let diff = repo
        .diff_tree_to_workdir_with_index(Some(&tree), Some(&mut opts))
        .ok()?;
    let mut paths = BTreeSet::new();
    for delta in diff.deltas() {
        for file in [delta.old_file(), delta.new_file()] {
            if let Some(p) = file.path() {
                paths.insert(p.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    (paths.len() <= MAX_APPROX_EXCLUDED).then(|| paths.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::retrieval::index_state::write_index_state;
    use std::path::PathBuf;

    struct Fx {
        _dir: tempfile::TempDir,
        main: PathBuf,
        wt: PathBuf,
    }

    fn commit_all(repo: &git2::Repository, msg: &str) {
        let mut index = repo.index().unwrap();
        index
            .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
            .unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let sig = git2::Signature::now("t", "t@e").unwrap();
        let parents: Vec<git2::Commit> = repo
            .head()
            .ok()
            .and_then(|h| h.peel_to_commit().ok())
            .into_iter()
            .collect();
        let refs: Vec<&git2::Commit> = parents.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, msg, &tree, &refs)
            .unwrap();
    }

    /// A real repo `main` with `a.rs` and `b.rs` committed, its index sidecar written at that
    /// commit, and a real linked worktree `wt` of it.
    fn fixture() -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main");
        std::fs::create_dir_all(&main).unwrap();
        let repo = git2::Repository::init(&main).unwrap();
        std::fs::write(main.join("a.rs"), "fn a() {}\n").unwrap();
        std::fs::write(main.join("b.rs"), "fn b() {}\n").unwrap();
        commit_all(&repo, "init");
        write_index_state(&main).unwrap();
        let wt = dir.path().join("wt");
        repo.worktree("wt", &wt, None).unwrap();
        Fx {
            _dir: dir,
            main,
            wt,
        }
    }

    fn write_sidecar(main: &Path, commit: &str) {
        std::fs::create_dir_all(main.join(".codescout")).unwrap();
        std::fs::write(
            main.join(".codescout/index-state.json"),
            format!(
                r#"{{"last_indexed_commit":"{commit}","last_indexed_at":"2026-01-01T00:00:00Z","schema_version":4}}"#
            ),
        )
        .unwrap();
    }

    fn set(fx: &Fx) -> Option<Vec<String>> {
        approximate_changed_paths(&fx.main, &fx.wt)
    }

    #[test]
    fn edited_and_untracked_files_are_in_the_set() {
        let fx = fixture();
        std::fs::write(fx.wt.join("a.rs"), "fn a() { 1; }\n").unwrap();
        std::fs::write(fx.wt.join("new.rs"), "fn n() {}\n").unwrap();
        assert_eq!(
            set(&fx),
            Some(vec!["a.rs".to_string(), "new.rs".to_string()])
        );
    }

    #[test]
    fn a_deleted_file_is_in_the_set() {
        let fx = fixture();
        std::fs::remove_file(fx.wt.join("b.rs")).unwrap();
        assert_eq!(set(&fx), Some(vec!["b.rs".to_string()]));
    }

    #[test]
    fn a_renamed_file_lists_both_paths() {
        let fx = fixture();
        std::fs::rename(fx.wt.join("a.rs"), fx.wt.join("c.rs")).unwrap();
        assert_eq!(set(&fx), Some(vec!["a.rs".to_string(), "c.rs".to_string()]));
    }

    #[test]
    fn a_commit_made_in_the_worktree_after_the_indexed_commit_counts() {
        let fx = fixture();
        let wt_repo = git2::Repository::open(&fx.wt).unwrap();
        std::fs::write(fx.wt.join("a.rs"), "fn a() { 2; }\n").unwrap();
        commit_all(&wt_repo, "edit a in the worktree");
        assert_eq!(set(&fx), Some(vec!["a.rs".to_string()]));
    }

    #[test]
    fn an_empty_last_indexed_commit_gives_none() {
        let fx = fixture();
        write_sidecar(&fx.main, "");
        std::fs::write(fx.wt.join("a.rs"), "fn a() { 3; }\n").unwrap();
        assert_eq!(set(&fx), None);
    }

    #[test]
    fn an_unresolvable_commit_gives_none() {
        let fx = fixture();
        write_sidecar(&fx.main, &"deadbeef".repeat(5));
        assert_eq!(set(&fx), None);
    }

    #[test]
    fn a_set_over_the_cap_gives_none_and_exactly_the_cap_gives_some() {
        let fx = fixture();
        for i in 0..MAX_APPROX_EXCLUDED {
            std::fs::write(fx.wt.join(format!("n{i:04}.rs")), "x\n").unwrap();
        }
        assert_eq!(set(&fx).map(|v| v.len()), Some(MAX_APPROX_EXCLUDED));
        std::fs::write(fx.wt.join("one_more.rs"), "x\n").unwrap();
        assert_eq!(set(&fx), None);
    }

    #[test]
    fn ignored_files_are_not_in_the_set() {
        let fx = fixture();
        std::fs::write(fx.wt.join(".gitignore"), "*.log\n").unwrap();
        std::fs::write(fx.wt.join("x.log"), "noise\n").unwrap();
        // `.gitignore` is itself an untracked file; `x.log` is ignored.
        assert_eq!(set(&fx), Some(vec![".gitignore".to_string()]));
    }
}
