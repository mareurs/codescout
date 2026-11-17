//! The path of the running `codescout` binary, in a form a child process can start.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Result};

/// The running binary's path: `std::env::current_exe()`, and when that file no longer exists (a
/// rebuild replaced it while this process ran, so Linux reports `<path> (deleted)`), the path
/// without that suffix if the rebuilt file is there.
///
/// Errors when neither path names a file.
pub fn self_exe() -> Result<PathBuf> {
    let exe = std::env::current_exe()
        .map_err(|e| anyhow!("cannot determine the codescout binary path: {e}"))?;
    live_path(exe)
}

/// `exe` when it exists, else `exe` without a trailing ` (deleted)` when that exists, else an
/// error.
fn live_path(exe: PathBuf) -> Result<PathBuf> {
    if exe.exists() {
        return Ok(exe);
    }
    if let Some(live) = strip_deleted_suffix(&exe) {
        if live.exists() {
            return Ok(live);
        }
    }
    bail!("the codescout binary {} no longer exists", exe.display())
}

/// `exe` without a trailing ` (deleted)`; `None` when it has none.
fn strip_deleted_suffix(exe: &Path) -> Option<PathBuf> {
    exe.to_string_lossy()
        .strip_suffix(" (deleted)")
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_running_test_binary_is_found() {
        let exe = self_exe().unwrap();
        assert!(exe.is_file(), "{} is not a file", exe.display());
        assert!(!exe.to_string_lossy().ends_with(" (deleted)"));
    }

    #[test]
    fn an_existing_path_is_returned_as_given() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("codescout");
        std::fs::write(&exe, "").unwrap();
        assert_eq!(live_path(exe.clone()).unwrap(), exe);
    }

    #[test]
    fn a_deleted_marker_is_stripped_when_the_rebuilt_file_exists() {
        let dir = tempfile::tempdir().unwrap();
        let rebuilt = dir.path().join("codescout");
        std::fs::write(&rebuilt, "").unwrap();
        let marked = PathBuf::from(format!("{} (deleted)", rebuilt.display()));
        assert_eq!(live_path(marked).unwrap(), rebuilt);
    }

    #[test]
    fn a_deleted_marker_with_no_rebuilt_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let marked = dir.path().join("codescout (deleted)");
        let err = live_path(marked).unwrap_err().to_string();
        assert!(err.contains("no longer exists"), "{err}");
    }

    #[test]
    fn only_a_trailing_marker_is_stripped() {
        assert_eq!(
            strip_deleted_suffix(Path::new("/a/codescout (deleted)")),
            Some(PathBuf::from("/a/codescout"))
        );
        assert_eq!(strip_deleted_suffix(Path::new("/a/codescout")), None);
        assert_eq!(
            strip_deleted_suffix(Path::new("/a (deleted)/codescout")),
            None
        );
    }
}
