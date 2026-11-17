//! The per-user secret that a stamp is keyed with, so a repository cannot commit a stamp that
//! passes for one this user's setup wrote.
//!
//! The key is [`KEY_LEN`] random bytes in `<dir>/key`, where `<dir>` is
//! `<user cache dir>/codescout/py-stamp/` in production ([`default_key_dir`]) and a temporary
//! directory in tests. `<dir>` is made with mode 0700 and must pass
//! [`verify_private_dir`](crate::util::private_dir::verify_private_dir) on every use; the key file
//! must be a regular file (never a link), owned by the effective user, with no group or other
//! permission bit, and exactly [`KEY_LEN`] bytes long. Anything else is refused, never repaired.

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::util::private_dir::{create_private_dir, effective_uid, verify_private_dir, Uid};

/// How many bytes the key holds.
pub(crate) const KEY_LEN: usize = 32;
/// The key file's name inside the key directory.
const KEY_FILE: &str = "key";

/// `<user cache dir>/codescout/py-stamp/` (the cache directory as `src/tools/self_path.rs` picks
/// it: `dirs::cache_dir()`, else `dirs::data_local_dir()`); `None` when the platform has neither.
pub(crate) fn default_key_dir() -> Option<PathBuf> {
    let cache = dirs::cache_dir().or_else(dirs::data_local_dir)?;
    Some(cache.join("codescout").join("py-stamp"))
}

/// The key file inside `dir`.
pub(crate) fn key_path(dir: &Path) -> PathBuf {
    dir.join(KEY_FILE)
}

/// The key in `dir`, or `None` when there is none yet. Creates nothing.
pub(crate) fn load(dir: &Path) -> Result<Option<[u8; KEY_LEN]>> {
    check_dir(dir)?;
    read_key(&key_path(dir), effective_uid())
}

/// The key in `dir`, created first when there is none. Safe for several processes at once: a
/// creator writes its key under a temporary name and links it into place, so the first link wins
/// and every caller reads the key that won.
pub(crate) fn load_or_create(dir: &Path) -> Result<[u8; KEY_LEN]> {
    let path = key_path(dir);
    if let Some(parent) = dir.parent() {
        fs::create_dir_all(parent).with_context(|| {
            format!(
                "creating {}, the directory of the stamp key {}",
                parent.display(),
                path.display()
            )
        })?;
    }
    create_private_dir(dir).with_context(|| {
        format!(
            "creating {}, the directory of the stamp key {}",
            dir.display(),
            path.display()
        )
    })?;
    if let Some(key) = load(dir)? {
        return Ok(key);
    }
    write_new_key(dir, &path)?;
    load(dir)?.with_context(|| {
        format!(
            "the stamp key {} vanished after it was written",
            path.display()
        )
    })
}

/// Refuses a key directory that is not private to the effective user.
fn check_dir(dir: &Path) -> Result<()> {
    verify_private_dir(dir, effective_uid()).map_err(|refusal| {
        anyhow::anyhow!(
            "the stamp key {} cannot be used, because its directory {} is not private to you: \
             {refusal}",
            key_path(dir).display(),
            dir.display()
        )
    })
}

/// Reads the key at `path` as the user `uid`; `None` when the file does not exist.
fn read_key(path: &Path, uid: Uid) -> Result<Option<[u8; KEY_LEN]>> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let mut file = match options.open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(e).with_context(|| {
                format!(
                    "opening the stamp key {} (it must be a regular file, not a link)",
                    path.display()
                )
            })
        }
    };
    let meta = file
        .metadata()
        .with_context(|| format!("reading the stamp key {}", path.display()))?;
    if !meta.is_file() {
        bail!("the stamp key {} is not a regular file", path.display());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.uid() != uid {
            bail!(
                "the stamp key {} is owned by uid {}, not by uid {uid}",
                path.display(),
                meta.uid()
            );
        }
        let mode = meta.mode() & 0o777;
        if mode & 0o077 != 0 {
            bail!(
                "the stamp key {} has mode {mode:04o}: it must be readable and writable by its \
                 owner only (0600)",
                path.display()
            );
        }
    }
    #[cfg(not(unix))]
    let _ = uid;
    if meta.len() != KEY_LEN as u64 {
        bail!(
            "the stamp key {} holds {} bytes, not {KEY_LEN}",
            path.display(),
            meta.len()
        );
    }
    let mut key = [0u8; KEY_LEN];
    file.read_exact(&mut key)
        .with_context(|| format!("reading the stamp key {}", path.display()))?;
    Ok(Some(key))
}

/// Writes a fresh key under a temporary name in `dir` and links it to `path`. A key another
/// process linked first is kept.
fn write_new_key(dir: &Path, path: &Path) -> Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

    let temp = dir.join(format!(
        ".key.tmp-{}-{}",
        std::process::id(),
        NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options.open(&temp).and_then(|mut file| {
        file.write_all(&fresh_key())?;
        file.sync_all()
    });
    let linked = written.and_then(|()| match fs::hard_link(&temp, path) {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        other => other,
    });
    let _ = fs::remove_file(&temp);
    linked.with_context(|| format!("writing the stamp key {}", path.display()))
}

/// [`KEY_LEN`] bytes from the operating system's random source: two version-4 UUIDs, which
/// `uuid` draws from `getrandom` (244 random bits in all).
fn fresh_key() -> [u8; KEY_LEN] {
    let mut key = [0u8; KEY_LEN];
    key[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    key[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_created_once_and_read_back() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("keys");
        assert_eq!(
            load(&dir).ok().flatten(),
            None,
            "no key before the first use"
        );

        let first = load_or_create(&dir).unwrap();
        let second = load_or_create(&dir).unwrap();

        assert_eq!(
            first, second,
            "the second use reads the key the first wrote"
        );
        assert_eq!(load(&dir).unwrap(), Some(first));
        assert_ne!(first, [0u8; KEY_LEN]);
        let other = tempfile::tempdir().unwrap();
        assert_ne!(
            load_or_create(&other.path().join("keys")).unwrap(),
            first,
            "two key directories hold two keys"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_new_key_and_its_directory_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("keys");
        load_or_create(&dir).unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&key_path(&dir)), 0o600);
        assert_eq!(
            fs::read_dir(&dir).unwrap().count(),
            1,
            "no temporary file is left"
        );
    }

    #[test]
    fn parallel_creators_agree_on_one_key() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("keys");
        let keys: Vec<_> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..8)
                .map(|_| scope.spawn(|| load_or_create(&dir).unwrap()))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert!(keys.windows(2).all(|w| w[0] == w[1]), "one key won");
    }

    // mutation: drop the mode check in `read_key`.
    #[cfg(unix)]
    #[test]
    fn a_key_readable_by_group_or_other_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("keys");
        load_or_create(&dir).unwrap();
        let path = key_path(&dir);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();

        let err = load_or_create(&dir).unwrap_err();

        let text = format!("{err:#}");
        assert!(text.contains(&path.display().to_string()), "{text}");
        assert!(text.contains("0644"), "{text}");
    }

    // A file owned by another user cannot be made without root, so the owner the check expects
    // is changed instead.
    // mutation: drop the owner check in `read_key`.
    #[cfg(unix)]
    #[test]
    fn a_key_owned_by_another_user_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("keys");
        load_or_create(&dir).unwrap();
        let path = key_path(&dir);

        let err = read_key(&path, effective_uid().wrapping_add(1)).unwrap_err();

        let text = format!("{err:#}");
        assert!(text.contains("owned by uid"), "{text}");
        assert!(text.contains(&path.display().to_string()), "{text}");
        assert!(read_key(&path, effective_uid()).unwrap().is_some());
    }

    // mutation: open the key without O_NOFOLLOW.
    #[cfg(unix)]
    #[test]
    fn a_key_that_is_a_symlink_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let real = elsewhere.path().join("keys");
        load_or_create(&real).unwrap();
        let dir = tmp.path().join("keys");
        create_private_dir(&dir).unwrap();
        std::os::unix::fs::symlink(key_path(&real), key_path(&dir)).unwrap();

        let err = load_or_create(&dir).unwrap_err();

        assert!(format!("{err:#}").contains("not a link"), "{err:#}");
    }

    // mutation: drop `check_dir` from `load`.
    #[cfg(unix)]
    #[test]
    fn a_key_directory_writable_by_others_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("keys");
        load_or_create(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o777)).unwrap();

        let err = load_or_create(&dir).unwrap_err();

        let text = format!("{err:#}");
        assert!(
            text.contains(&key_path(&dir).display().to_string()),
            "{text}"
        );
        assert!(text.contains("writable by group or other"), "{text}");
    }

    // m-2: the refusal is one sentence, with the directory check's own reason after a colon.
    // mutation: join the two texts with "is" again ("... is mode 0777 is writable ...").
    #[cfg(unix)]
    #[test]
    fn the_key_directory_refusal_reads_as_one_sentence() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("keys");
        load_or_create(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o777)).unwrap();

        let text = format!("{:#}", load(&dir).unwrap_err());

        assert_eq!(
            text,
            format!(
                "the stamp key {} cannot be used, because its directory {} is not private to \
                 you: mode 0777 is writable by group or other",
                key_path(&dir).display(),
                dir.display()
            )
        );
    }

    #[test]
    fn a_key_of_the_wrong_length_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("keys");
        load_or_create(&dir).unwrap();
        let path = key_path(&dir);
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"x").unwrap();

        let err = load_or_create(&dir).unwrap_err();

        assert!(format!("{err:#}").contains("33 bytes"), "{err:#}");
    }

    #[test]
    fn a_key_directory_that_cannot_be_made_is_an_error_that_names_the_key() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("a-file");
        fs::write(&file, "x").unwrap();
        let dir = file.join("keys");

        let err = load_or_create(&dir).unwrap_err();

        assert!(
            format!("{err:#}").contains(&key_path(&dir).display().to_string()),
            "{err:#}"
        );
    }
}
