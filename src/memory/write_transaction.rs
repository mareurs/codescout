//! One cooperative lease for the read/check/backup/replace/anchor transaction.
//! External writers that ignore this lease are outside this guarantee.
use super::MemoryStore;
use anyhow::{bail, Context, Result};
use fs4::fs_std::FileExt;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The message of [`LockTimedOut`]. Not a way to recognise the error: a caller finds it by its
/// type, because a text comparison stops matching as soon as anyone adds a `.context(...)`.
const LOCK_TIMED_OUT: &str = "memory write lock timed out; another process is writing this store";

/// The error [`WriteTransaction::begin`] returns when another process held the store's write
/// lock for its whole wait. A caller that can tell the agent to retry finds it with
/// `downcast_ref::<LockTimedOut>()`, which sees through any `.context(...)` laid over it; its
/// message is [`LOCK_TIMED_OUT`].
#[derive(Debug)]
pub(crate) struct LockTimedOut;

impl std::fmt::Display for LockTimedOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(LOCK_TIMED_OUT)
    }
}

impl std::error::Error for LockTimedOut {}

/// A write lease held by a test, so that a second writer meets a contended lock.
#[cfg(test)]
pub(crate) struct HeldLease(#[allow(dead_code)] WriteTransaction);

/// Take the write lease of `store` and keep it until the value is dropped.
#[cfg(test)]
pub(crate) fn hold_lease(store: &MemoryStore, topic: &str) -> Result<HeldLease> {
    WriteTransaction::begin(store, topic).map(HeldLease)
}

pub(super) struct WriteTransaction {
    // Independent open-file descriptions contend even inside the same process.
    // Keep this stable inode; unlinking it would split the lock population.
    _lease: File,
    path: PathBuf,
    relative: PathBuf,
    history: PathBuf,
    existing: Option<String>,
}

impl WriteTransaction {
    pub(super) fn begin(store: &MemoryStore, topic: &str) -> Result<Self> {
        Self::prepare(store, topic, true)
    }

    pub(super) fn begin_delete(store: &MemoryStore, topic: &str) -> Result<Self> {
        Self::prepare(store, topic, false)
    }

    fn prepare(store: &MemoryStore, topic: &str, read_existing: bool) -> Result<Self> {
        std::fs::create_dir_all(store.dir())?;
        let root = store
            .dir()
            .canonicalize()
            .context("pin memory store root")?;
        let relative = store
            .topic_path(topic)
            .strip_prefix(store.dir())?
            .to_owned();
        if relative
            .components()
            .next()
            .is_some_and(|c| c.as_os_str() == ".history")
        {
            bail!("the .history memory namespace is reserved");
        }
        let history = root.join(".history");
        private_dir(&history)?;
        let lease = open_lock(&history.join("write.lock"))?;
        let started = Instant::now();
        loop {
            match lease.try_lock_exclusive() {
                Ok(()) => break,
                Err(e) if e.raw_os_error() == fs4::lock_contended_error().raw_os_error() => {
                    if started.elapsed() >= Duration::from_secs(5) {
                        return Err(LockTimedOut.into());
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(e) => return Err(e).context("acquire memory write lock"),
            }
        }
        ensure_ignore(&history)?;
        let path = root.join(&relative);
        safe_topic_parent(&root, relative.parent().unwrap_or(Path::new("")))?;
        let exists = match std::fs::symlink_metadata(&path) {
            Ok(m) if m.file_type().is_file() => true,
            Ok(_) => bail!("memory target must be a regular file: {}", path.display()),
            Err(e) if e.kind() == ErrorKind::NotFound => false,
            Err(e) => return Err(e).context("inspect existing memory"),
        };
        let existing = if exists && read_existing {
            Some(
                String::from_utf8(
                    std::fs::read(&path).context("read existing memory before overwrite")?,
                )
                .context("existing memory is not valid UTF-8; preserve it and repair explicitly")?,
            )
        } else {
            None
        };
        Ok(Self {
            _lease: lease,
            path,
            relative,
            history,
            existing,
        })
    }

    pub(super) fn dir(&self) -> &Path {
        self.history
            .parent()
            .expect("history is below the pinned memory root")
    }

    pub(super) fn existing(&self) -> Option<&str> {
        self.existing.as_deref()
    }

    pub(super) fn write(&self, content: &str) -> Result<()> {
        if let Some(old) = &self.existing {
            let mut backup_dir = self.history.clone();
            for component in self.relative.components() {
                backup_dir.push(component.as_os_str());
                private_dir(&backup_dir)?;
            }
            let backup = backup_dir.join(format!("{}.md.bak", uuid::Uuid::new_v4()));
            // Never expose partial bytes under a recoverable history filename.
            let mut file = tempfile::Builder::new()
                .prefix(".backup-")
                .suffix(".pending")
                .tempfile_in(&backup_dir)
                .context("create exclusive memory backup staging")?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                file.as_file()
                    .set_permissions(std::fs::Permissions::from_mode(0o600))?;
            }
            file.as_file_mut()
                .write_all(old.as_bytes())
                .context("write exact memory backup")?;
            file.as_file().sync_all().context("sync memory backup")?;
            file.persist_noclobber(&backup)
                .map_err(|e| e.error)
                .context("publish complete memory backup")?;
            sync_directory(&backup_dir)?;
        }
        let parent = self.path.parent().context("memory target has no parent")?;
        // A new topic gets the default `0666 & !umask` of a plain new file (the umask still
        // narrows it). `NamedTempFile::new_in` alone would leave the staging file `0600`, and
        // `persist` would carry that into place. An existing topic keeps its own mode below.
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut staging = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            staging.permissions(std::fs::Permissions::from_mode(0o666));
        }
        let mut staged = staging.tempfile_in(parent).context("stage memory write")?;
        if let Ok(meta) = std::fs::symlink_metadata(&self.path) {
            staged.as_file().set_permissions(meta.permissions())?;
        }
        staged.as_file_mut().write_all(content.as_bytes())?;
        staged.as_file().sync_all()?;
        staged
            .persist(&self.path)
            .map_err(|e| e.error)
            .context("publish memory write")?;
        if let Err(err) = super::metadata::record_write(&self.path, self.existing(), content) {
            tracing::warn!(path = %self.path.display(), %err, "memory dates could not be saved");
        }
        Ok(())
    }

    pub(crate) fn mark_verified(&self) -> Result<()> {
        let content = self
            .existing()
            .context("memory disappeared before verification")?;
        super::metadata::record_verified(&self.path, content)
    }

    pub(super) fn delete(&self) -> Result<()> {
        match std::fs::remove_file(&self.path) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        if let Err(err) = super::metadata::remove(&self.path) {
            tracing::warn!(path = %self.path.display(), %err, "memory dates could not be removed");
        }
        Ok(())
    }
}

fn private_dir(path: &Path) -> Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_dir() => {}
        Ok(_) => bail!(
            "memory history must contain real directories: {}",
            path.display()
        ),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            #[cfg_attr(not(unix), allow(unused_mut))]
            let mut builder = std::fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(path) {
                Ok(()) => {}
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    let m = std::fs::symlink_metadata(path)?;
                    if !m.file_type().is_dir() {
                        bail!("unsafe memory history directory: {}", path.display());
                    }
                }
                Err(e) => return Err(e.into()),
            }
        }
        Err(e) => return Err(e.into()),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    sync_directory(path.parent().context("history directory has no parent")?)?;
    Ok(())
}

fn safe_topic_parent(root: &Path, relative: &Path) -> Result<()> {
    let mut path = root.to_owned();
    for component in relative.components() {
        path.push(component.as_os_str());
        match std::fs::symlink_metadata(&path) {
            Ok(m) if m.file_type().is_dir() => {}
            Ok(_) => bail!("memory parent must be a real directory: {}", path.display()),
            Err(e) if e.kind() == ErrorKind::NotFound => match std::fs::create_dir(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    if !std::fs::symlink_metadata(&path)?.file_type().is_dir() {
                        bail!("unsafe memory parent: {}", path.display());
                    }
                }
                Err(e) => return Err(e.into()),
            },
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn ensure_ignore(history: &Path) -> Result<()> {
    let path = history.join(".gitignore");
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    match options.open(&path) {
        Ok(mut file) => {
            file.write_all(b"*\n")?;
            file.sync_all()?;
        }
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            if !std::fs::symlink_metadata(&path)?.file_type().is_file() {
                bail!("memory history .gitignore must be a regular file");
            }
            if std::fs::read(&path)? != b"*\n" {
                bail!("memory history .gitignore must ignore all history files (*)");
            }
        }
        Err(e) => return Err(e).context("protect memory history from git"),
    }
    sync_directory(history)?;
    Ok(())
}

fn open_lock(path: &Path) -> Result<File> {
    if let Ok(m) = std::fs::symlink_metadata(path) {
        if !m.file_type().is_file() {
            bail!("memory write lock must be a regular file");
        }
    }
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    let file = options
        .open(path)
        .context("open stable memory write lock")?;
    if !file.metadata()?.file_type().is_file() {
        bail!("memory write lock must be a regular file");
    }
    Ok(file)
}

fn sync_directory(path: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(path)?
        .sync_all()
        .context("sync memory history directory")?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn mode_of(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    /// A new topic gets the mode a plain new file gets under the same umask, not the 0600 of the
    /// staging file. Compared with a file that `std::fs::write` creates in the same directory, so
    /// the test needs no umask value.
    #[test]
    fn a_new_topic_gets_the_mode_of_a_plain_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = MemoryStore::from_dir(dir.path().to_path_buf()).unwrap();
        let plain = dir.path().join("plain.txt");
        std::fs::write(&plain, "x").unwrap();

        store.write("new-topic", "# t\n\n## A\n\nx\n").unwrap();

        assert_eq!(mode_of(&store.topic_path("new-topic")), mode_of(&plain));
    }

    /// An existing topic keeps its own mode across a write, so a private topic stays private.
    #[test]
    fn an_existing_private_topic_stays_private_after_a_write() {
        let dir = tempfile::tempdir().unwrap();
        let store = MemoryStore::from_dir(dir.path().to_path_buf()).unwrap();
        store.write("private-topic", "# t\n\n## A\n\nx\n").unwrap();
        let topic = store.topic_path("private-topic");
        std::fs::set_permissions(&topic, std::fs::Permissions::from_mode(0o600)).unwrap();

        store.write("private-topic", "# t\n\n## A\n\ny\n").unwrap();

        assert_eq!(mode_of(&topic), 0o600);
    }

    /// A caller finds the lock timeout by its type, so a `.context(...)` that a later change lays
    /// over it cannot hide it. The test waits out the 5 s of the lock limit; it asserts no upper
    /// bound, so a loaded host only makes it slower.
    #[test]
    fn a_contended_lease_gives_the_typed_timeout_through_added_context() {
        let dir = tempfile::tempdir().unwrap();
        let store = MemoryStore::from_dir(dir.path().to_path_buf()).unwrap();
        let _held = WriteTransaction::begin(&store, "t").unwrap();

        let Err(error) = WriteTransaction::begin(&store, "t") else {
            panic!("a second writer must not get the lease while the first holds it");
        };
        let wrapped = error.context("a layer added later");

        assert!(
            wrapped.downcast_ref::<LockTimedOut>().is_some(),
            "the timeout is not found through the context: {wrapped:#}"
        );
    }
}
