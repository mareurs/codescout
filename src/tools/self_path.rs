//! Makes the word `codescout` resolve inside `run_command` children.
//!
//! A child gets one extra `PATH` entry at the front: a directory that holds a single entry,
//! `codescout`, a link to the running binary. The binary's own directory (`target/release/`
//! here) is never put on `PATH`, because that would expose every other file built next to it.
//!
//! The directory is named by a hash of the binary's path, not of its contents, so a rebuild in
//! place keeps the directory and the link then resolves to the new build. It lives in the user
//! cache directory, outside any checkout.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The name of the one entry in the link directory.
#[cfg(unix)]
const LINK_NAME: &str = "codescout";

/// The start of the name a creator gives its link before it renames it onto `LINK_NAME`.
#[cfg(unix)]
const TEMP_PREFIX: &str = ".link-";

/// A directory that holds one entry, `codescout`, a link to `exe`. Created on first use as
/// `<cache_root>/codescout/self-bin/<hex of a hash of exe>/`. `None` on any failure.
///
/// The directory goes first on every child's `PATH`, so an existing one is used only when it
/// passes [`directory_is_trusted`]; nothing in it is deleted when it does not.
///
/// Safe for several processes to call together: the link is made under a unique temporary name
/// and renamed onto `codescout`, which replaces any earlier entry in one step. Needs an absolute
/// `exe`, because the link target is stored as given.
#[cfg(unix)]
pub(crate) fn link_dir_for(exe: &Path, cache_root: &Path) -> Option<PathBuf> {
    use sha2::{Digest, Sha256};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::symlink;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

    if !exe.is_absolute() {
        return None;
    }
    let digest = Sha256::digest(exe.as_os_str().as_bytes());
    let dir = cache_root
        .join("codescout")
        .join("self-bin")
        .join(hex::encode(&digest[..16]));
    let link = dir.join(LINK_NAME);
    if std::fs::read_link(&link).is_ok_and(|target| target == exe) && directory_is_trusted(&dir) {
        return Some(dir);
    }
    std::fs::create_dir_all(dir.parent()?).ok()?;
    crate::util::private_dir::create_private_dir(&dir).ok()?;
    if !directory_is_trusted(&dir) {
        return None;
    }
    let temp = dir.join(format!(
        "{TEMP_PREFIX}{}-{}",
        std::process::id(),
        NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_file(&temp);
    symlink(exe, &temp).ok()?;
    if std::fs::rename(&temp, &link).is_err() {
        let _ = std::fs::remove_file(&temp);
        return None;
    }
    Some(dir)
}

/// Whether an existing link directory may be put on a child's `PATH`: a real directory, owned by
/// the effective user, writable by no one else, that holds nothing but `codescout` and the
/// temporary links of a creator that is running or died (`.link-<pid>-<n>`).
#[cfg(unix)]
fn directory_is_trusted(dir: &Path) -> bool {
    use crate::util::private_dir::{effective_uid, verify_private_dir};

    if verify_private_dir(dir, effective_uid()).is_err() {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.into_iter().all(|entry| {
        entry.is_ok_and(|entry| {
            let name = entry.file_name();
            name == LINK_NAME
                || (is_temp_link_name(&name)
                    && entry.file_type().is_ok_and(|kind| kind.is_symlink()))
        })
    })
}

/// `.link-<digits>-<digits>`: the name a creator gives its link before the rename.
#[cfg(unix)]
fn is_temp_link_name(name: &OsStr) -> bool {
    let Some(rest) = name
        .to_str()
        .and_then(|name| name.strip_prefix(TEMP_PREFIX))
    else {
        return false;
    };
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    rest.split_once('-')
        .is_some_and(|(pid, n)| is_number(pid) && is_number(n))
}

/// Creating a link needs privileges on Windows, so there the link directory is not made and
/// nothing changes for the child.
#[cfg(not(unix))]
pub(crate) fn link_dir_for(exe: &Path, cache_root: &Path) -> Option<PathBuf> {
    let _ = (exe, cache_root);
    None
}

/// The link directory of the running binary, made once per process. `None` when the binary's
/// path, the cache directory or the write is unavailable.
pub(crate) fn link_dir() -> Option<&'static Path> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe = crate::util::self_exe::self_exe().ok()?;
        let cache_root = dirs::cache_dir().or_else(dirs::data_local_dir)?;
        link_dir_for(&exe, &cache_root)
    })
    .as_deref()
}

/// `current` with `dir` as its first entry. `current` itself when `dir` is already first; just
/// `dir` when there is no `current`. When the entries cannot be joined (one contains the path
/// separator), `current` is returned as it is.
pub(crate) fn path_with(dir: &Path, current: Option<&OsStr>) -> OsString {
    let Some(current) = current else {
        return dir.as_os_str().to_owned();
    };
    let entries: Vec<PathBuf> = std::env::split_paths(current).collect();
    if entries.first().is_some_and(|first| first == dir) {
        return current.to_owned();
    }
    std::env::join_paths(std::iter::once(dir.to_path_buf()).chain(entries))
        .unwrap_or_else(|_| current.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::ffi::OsString;

    fn fake_exe(dir: &Path) -> PathBuf {
        let exe = dir.join("target").join("release").join("codescout");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, "#!/bin/sh\n").unwrap();
        exe
    }

    #[cfg(unix)]
    fn entries(dir: &Path) -> Vec<OsString> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect()
    }

    #[cfg(unix)]
    #[test]
    fn the_link_dir_holds_exactly_one_entry_that_resolves_to_the_exe() {
        let work = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let exe = fake_exe(work.path());
        let dir = link_dir_for(&exe, cache.path()).expect("link dir");
        assert_eq!(entries(&dir), vec![OsString::from("codescout")]);
        assert_eq!(
            std::fs::canonicalize(dir.join("codescout")).unwrap(),
            std::fs::canonicalize(&exe).unwrap()
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_link_dir_is_outside_any_directory_passed_as_the_checkout() {
        let work = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let exe = fake_exe(work.path());
        let dir = link_dir_for(&exe, cache.path()).expect("link dir");
        assert!(dir.starts_with(cache.path()), "{}", dir.display());
        assert!(!dir.starts_with(work.path()), "{}", dir.display());
    }

    #[cfg(unix)]
    #[test]
    fn a_second_call_reuses_the_directory() {
        use std::os::unix::fs::MetadataExt;
        let work = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let exe = fake_exe(work.path());
        let first = link_dir_for(&exe, cache.path()).expect("link dir");
        // The inode tells a reused link from a remade one; the link target is the same for both.
        let inode_before = std::fs::symlink_metadata(first.join("codescout"))
            .unwrap()
            .ino();
        let second = link_dir_for(&exe, cache.path()).expect("link dir");
        assert_eq!(first, second);
        assert_eq!(entries(&second), vec![OsString::from("codescout")]);
        assert_eq!(
            std::fs::symlink_metadata(second.join("codescout"))
                .unwrap()
                .ino(),
            inode_before
        );
    }

    #[cfg(unix)]
    #[test]
    fn an_existing_directory_with_another_entry_is_not_trusted() {
        let work = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let exe = fake_exe(work.path());
        let dir = link_dir_for(&exe, cache.path()).expect("link dir");
        std::fs::write(dir.join("git"), "#!/bin/sh\n").unwrap();
        assert_eq!(link_dir_for(&exe, cache.path()), None);
        // Also when the link is missing: a planted entry in a fresh-looking directory is refused.
        std::fs::remove_file(dir.join("codescout")).unwrap();
        assert_eq!(link_dir_for(&exe, cache.path()), None);
    }

    #[cfg(unix)]
    #[test]
    fn an_existing_directory_writable_by_others_is_not_trusted() {
        use std::os::unix::fs::PermissionsExt;
        let work = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let exe = fake_exe(work.path());
        let dir = link_dir_for(&exe, cache.path()).expect("link dir");
        for mode in [0o777, 0o770, 0o707] {
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
            assert_eq!(link_dir_for(&exe, cache.path()), None, "mode {mode:o}");
        }
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(link_dir_for(&exe, cache.path()), Some(dir));
    }

    #[cfg(unix)]
    #[test]
    fn a_stale_temporary_link_beside_the_entry_does_not_fail_the_directory() {
        let work = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let exe = fake_exe(work.path());
        let dir = link_dir_for(&exe, cache.path()).expect("link dir");
        std::os::unix::fs::symlink(&exe, dir.join(".link-4242-7")).unwrap();
        assert_eq!(link_dir_for(&exe, cache.path()), Some(dir.clone()));
        // Only the shape of a temporary link name is tolerated, not any hidden entry.
        std::os::unix::fs::symlink(&exe, dir.join(".git")).unwrap();
        assert_eq!(link_dir_for(&exe, cache.path()), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_standing_where_the_directory_belongs_is_not_trusted() {
        let work = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let exe = fake_exe(work.path());
        let dir = link_dir_for(&exe, cache.path()).expect("link dir");
        let real = work.path().join("real");
        std::fs::rename(&dir, &real).unwrap();
        std::os::unix::fs::symlink(&real, &dir).unwrap();
        assert_eq!(link_dir_for(&exe, cache.path()), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_rebuild_in_place_keeps_the_directory_and_the_link_resolves_to_the_new_build() {
        let work = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let exe = fake_exe(work.path());
        let first = link_dir_for(&exe, cache.path()).expect("link dir");
        std::fs::remove_file(&exe).unwrap();
        std::fs::write(&exe, "new build").unwrap();
        let second = link_dir_for(&exe, cache.path()).expect("link dir");
        assert_eq!(first, second);
        assert_eq!(
            std::fs::read_to_string(second.join("codescout")).unwrap(),
            "new build"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_the_wrong_target_is_replaced() {
        let work = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let exe = fake_exe(work.path());
        let dir = link_dir_for(&exe, cache.path()).expect("link dir");
        std::fs::remove_file(dir.join("codescout")).unwrap();
        std::os::unix::fs::symlink(work.path().join("elsewhere"), dir.join("codescout")).unwrap();
        let again = link_dir_for(&exe, cache.path()).expect("link dir");
        assert_eq!(again, dir);
        assert_eq!(std::fs::read_link(dir.join("codescout")).unwrap(), exe);
        assert_eq!(entries(&dir), vec![OsString::from("codescout")]);
    }

    #[cfg(unix)]
    #[test]
    fn parallel_creators_end_with_one_entry_and_all_succeed() {
        let work = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let exe = fake_exe(work.path());
        let barrier = std::sync::Barrier::new(8);
        let dirs: Vec<Option<PathBuf>> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        barrier.wait();
                        link_dir_for(&exe, cache.path())
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let first = dirs[0].clone().expect("link dir");
        assert!(dirs.iter().all(|d| d.as_ref() == Some(&first)), "{dirs:?}");
        assert_eq!(entries(&first), vec![OsString::from("codescout")]);
    }

    #[test]
    fn an_unwritable_cache_root_gives_none() {
        let work = tempfile::tempdir().unwrap();
        let exe = fake_exe(work.path());
        // A cache root that sits below a regular file cannot be created, even by root.
        let blocker = work.path().join("blocker");
        std::fs::write(&blocker, "").unwrap();
        assert_eq!(link_dir_for(&exe, &blocker.join("cache")), None);
    }

    fn split(path: &OsStr) -> Vec<PathBuf> {
        std::env::split_paths(path).collect()
    }

    #[test]
    fn path_with_puts_the_dir_first_and_keeps_the_rest_in_order() {
        let dir = PathBuf::from("/self/bin");
        let current = std::env::join_paths(["/usr/local/bin", "/usr/bin", "/bin"]).unwrap();
        let joined = path_with(&dir, Some(&current));
        assert_eq!(
            split(&joined),
            [
                dir,
                PathBuf::from("/usr/local/bin"),
                PathBuf::from("/usr/bin"),
                PathBuf::from("/bin")
            ]
        );
    }

    #[test]
    fn path_with_does_not_repeat_a_dir_that_is_already_first() {
        let dir = PathBuf::from("/self/bin");
        let current = std::env::join_paths(["/self/bin", "/usr/bin"]).unwrap();
        assert_eq!(path_with(&dir, Some(&current)), current);
    }

    #[test]
    fn path_with_no_current_path_gives_just_the_dir() {
        let dir = PathBuf::from("/self/bin");
        assert_eq!(path_with(&dir, None), dir.as_os_str());
    }

    #[cfg(unix)]
    #[test]
    fn path_with_falls_back_to_the_original_when_the_dir_cannot_be_joined() {
        let dir = PathBuf::from("/bad:dir");
        let current = OsString::from("/usr/bin:/bin");
        assert_eq!(path_with(&dir, Some(&current)), current);
        assert_eq!(path_with(&dir, None), dir.as_os_str());
    }
}
