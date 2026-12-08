//! The anchored ledger: which anchored box entries a principal already holds, one file per
//! principal beside the guide ledgers (`<dir>/anchored-<principal>.json`).
//!
//! A native hook process and the MCP server both read and write it, so a read-modify-write
//! must not lose a stamp. [`GuideLedger::persist`] replaces the file by rename (a new inode),
//! so a lock on the ledger file would not exclude a second writer: the lock is the sidecar
//! `<ledger file>.lock`, which is never renamed or removed. Every failure to lock degrades to
//! "deliver again", never to "suppress". Design:
//! `docs/superpowers/specs/2026-12-08-native-tools-deliver-the-box-design.md` § D4.

use super::guide_ledger::{sanitize, GuideLedger};
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

/// Prefix of the ledger name of a principal's anchored ledger.
pub(crate) const ANCHORED_PREFIX: &str = "anchored-";

/// The ledger name of `principal`'s anchored ledger.
pub(crate) fn anchored_ledger_name(principal: &str) -> String {
    format!("{ANCHORED_PREFIX}{principal}")
}

/// Open the sidecar lock of the ledger `name` and take it exclusively (blocking). `None` when
/// the lock file cannot be opened or locked. The lock lives as long as the returned file.
fn lock_sidecar(dir: &Path, name: &str) -> Option<File> {
    let path: PathBuf = dir.join(format!("{}.json.lock", sanitize(name)));
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .ok()?;
    file.lock().ok()?;
    Some(file)
}

/// Run `f` on `principal`'s anchored ledger with the sidecar lock held: the ledger is loaded
/// after the lock is taken, and every mutation `f` makes is persisted before the lock drops.
/// If `dir` cannot be created or the lock cannot be taken, `f` runs on an empty in-memory
/// ledger instead: the caller delivers again and nothing is persisted.
// Remove this expectation when the delivery path calls it (Phase 1, Task 3).
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "first caller arrives with the native delivery path"
    )
)]
pub(crate) fn with_anchored_ledger<R>(
    dir: &Path,
    principal: &str,
    f: impl FnOnce(&mut GuideLedger) -> R,
) -> R {
    let name = anchored_ledger_name(principal);
    let locked = std::fs::create_dir_all(dir)
        .ok()
        .and_then(|()| lock_sidecar(dir, &name));
    match locked {
        Some(_lock) => {
            // `load` would `gc()` every ledger file in `dir`; the lock must not wait on that.
            let mut ledger = GuideLedger::load_without_gc(&name, Some(dir.to_path_buf()));
            f(&mut ledger)
        }
        None => f(&mut GuideLedger::anonymous(None)),
    }
}

/// Remove `principal`'s anchored ledger, so every anchored entry is delivered again. Under the
/// sidecar lock when it can be taken; a failed lock still removes (removing only re-arms).
pub(crate) fn clear_anchored_ledger(dir: &Path, principal: &str) {
    let name = anchored_ledger_name(principal);
    let file = dir.join(format!("{}.json", sanitize(&name)));
    if !file.exists() {
        return;
    }
    let _lock = lock_sidecar(dir, &name);
    let _ = std::fs::remove_file(&file);
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn a_stamp_survives_a_reload() {
        let dir = tempdir().unwrap();
        with_anchored_ledger(dir.path(), "s1", |l| l.insert("anchored:b/k".into()));
        let seen = with_anchored_ledger(dir.path(), "s1", |l| l.contains("anchored:b/k"));
        assert!(seen, "a stamp written by one call is read by the next");
    }

    /// The spike's lost-stamp case: `persist` replaces the ledger file by rename, so a lock on
    /// the ledger file itself would not exclude a second writer. Only the sidecar lock does.
    #[test]
    fn eight_threads_lose_no_stamp() {
        let dir = tempdir().unwrap();
        let path = dir.path().to_path_buf();
        let handles: Vec<_> = (0..8)
            .map(|t| {
                let path = path.clone();
                std::thread::spawn(move || {
                    for i in 0..50 {
                        with_anchored_ledger(&path, "s1", |l| {
                            l.insert(format!("anchored:t{t}/{i}"))
                        });
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        let held = with_anchored_ledger(dir.path(), "s1", |l| l.key_set());
        assert_eq!(held.len(), 400, "every one of 8 x 50 stamps is on disk");
    }

    #[test]
    fn the_lock_is_a_sidecar_file() {
        let dir = tempdir().unwrap();
        with_anchored_ledger(dir.path(), "s1", |l| l.insert("anchored:b/k".into()));
        assert!(dir.path().join("anchored-s1.json.lock").exists());
        let raw = std::fs::read_to_string(dir.path().join("anchored-s1.json")).unwrap();
        assert!(
            raw.contains("anchored:b/k"),
            "the ledger file holds the key"
        );
    }

    #[test]
    fn an_unlockable_directory_delivers_again() {
        let tmp = tempdir().unwrap();
        // A regular file where the directory should be: the lock file cannot be created.
        let not_a_dir = tmp.path().join("file");
        std::fs::write(&not_a_dir, "x").unwrap();
        let ran = with_anchored_ledger(&not_a_dir, "s1", |l| {
            assert!(l.key_set().is_empty(), "nothing is held: deliver again");
            true
        });
        assert!(ran, "the closure still runs");
    }

    #[test]
    fn clearing_removes_only_the_named_principals_file() {
        let dir = tempdir().unwrap();
        with_anchored_ledger(dir.path(), "s1", |l| l.insert("anchored:b/k".into()));
        with_anchored_ledger(dir.path(), "other", |l| l.insert("anchored:b/k".into()));
        clear_anchored_ledger(dir.path(), "s1");
        assert!(!dir.path().join("anchored-s1.json").exists());
        assert!(dir.path().join("anchored-other.json").exists());
        // Clearing what is not there is a no-op.
        clear_anchored_ledger(dir.path(), "never-written");
    }

    /// A clear that starts while a writer holds the lock waits for it. Without the lock in
    /// `clear_anchored_ledger`, the clear removes the file first and the writer's `persist` then
    /// writes the old stamps back: the compaction is undone and entries are suppressed.
    #[test]
    fn a_clear_waits_for_a_writer_that_holds_the_lock() {
        let dir = tempdir().unwrap();
        with_anchored_ledger(dir.path(), "s1", |l| l.insert("anchored:b/old".into()));
        let file = dir.path().join("anchored-s1.json");
        assert!(
            file.exists(),
            "precondition: the ledger already holds a stamp"
        );

        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let path = dir.path().to_path_buf();
        let writer = std::thread::spawn(move || {
            with_anchored_ledger(&path, "s1", |l| {
                held_tx.send(()).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(100));
                l.insert("anchored:b/new".into())
            })
        });
        held_rx.recv().unwrap();
        // The writer holds the lock and has loaded its stamps; it persists in ~100 ms.
        clear_anchored_ledger(dir.path(), "s1");
        writer.join().unwrap();

        assert!(
            !file.exists(),
            "the clear ran after the writer's persist, so the file is gone"
        );
    }
}
