//! The environment variables that make `git` act on another repository than the one it is asked
//! about.

/// The variables that redirect git, whatever the process exports: a hook or a parent git sets
/// them (`GIT_INDEX_FILE` in a pre-commit hook, `GIT_DIR` in a submodule command), and with one
/// of them set `git -C <dir>` reports another repository, or fails on a file that is not `<dir>`'s.
/// A command that must describe the repository at its own directory removes every one of these
/// (`Command::env_remove`). `lifecycle::scan::git` (src/librarian/lifecycle/scan.rs:46-53)
/// deliberately keeps its own list of three (GIT_DIR, GIT_INDEX_FILE, GIT_WORK_TREE), left alone on
/// purpose: it is not a violation of this list.
pub(crate) const GIT_REDIRECTING_ENV: [&str; 6] = [
    "GIT_DIR",
    "GIT_INDEX_FILE",
    "GIT_WORK_TREE",
    "GIT_PREFIX",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
];
