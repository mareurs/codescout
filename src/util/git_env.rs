//! The environment variables that make `git` act on another repository than the one it is asked
//! about.

/// The variables that redirect git, whatever the process exports: a hook or a parent git sets
/// them (`GIT_INDEX_FILE` in a pre-commit hook, `GIT_DIR` in a submodule command), and with one
/// of them set `git -C <dir>` reports another repository, or fails on a file that is not `<dir>`'s.
/// A command that must describe the repository at its own directory removes every one of these
/// (`Command::env_remove`). `lifecycle::scan::git` (`src/librarian/lifecycle/scan.rs`) keeps its
/// own list: its three redirecting names (`GIT_DIR`, `GIT_INDEX_FILE`, `GIT_WORK_TREE`) and the
/// three pathspec names `GIT_LITERAL_PATHSPECS`, `GIT_NOGLOB_PATHSPECS` and `GIT_GLOB_PATHSPECS`,
/// which change what its `ls-files` pathspec lists. It omits `GIT_PREFIX`, `GIT_COMMON_DIR` and
/// `GIT_OBJECT_DIRECTORY`: measured in
/// `docs/issues/2026-11-20-lifecycle-scan-lists-no-files-when-a-pathspec-variable-is-exported.md`,
/// they change nothing for its command. That is not a violation of this list.
pub(crate) const GIT_REDIRECTING_ENV: [&str; 6] = [
    "GIT_DIR",
    "GIT_INDEX_FILE",
    "GIT_WORK_TREE",
    "GIT_PREFIX",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
];
