//! Per-checkout stat-validated cache of anchor target cuts and SHA-256 hashes.
//!
//! Judging a repository's decision boxes hashes hundreds of files and runs tree-sitter symbol
//! extraction on every symbol-anchored source file. Between consecutive `codescout box` calls most
//! files are untouched. This cache stores the pure cut result (`Hash` or `Gone`) for each
//! `(rel_path, target)` keyed on the file's `stat` stamp, outside every checkout under the
//! resident cache root.
//!
//! Safety invariants:
//! - Only regular, non-symlink files are cached; symlinks always bypass the cache.
//! - A "racy-file" guard (like git's racy-git check) refuses to trust any cached entry whose file
//!   `mtime` is within [`RACY_GUARD`] of the cache's write timestamp or the current wall clock, so
//!   rapid rewrites within coarse filesystem timer granularity never produce false hits.
//! - The caller (`WorktreeHasher`) still checks `ReadDoor::refusal` before accepting a hit and
//!   still overlays `git diff HEAD` (`AnchorState::Edited` vs `AnchorState::Hash`).
//! - The cache header records the binary's version and git SHA, so any build that changes AST
//!   extraction or normalisation invalidates prior entries automatically.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::librarian::lifecycle::anchor::AnchorTarget;
use crate::librarian::lifecycle::resident;

const CACHE_FORMAT_VERSION: u32 = 1;
const BUILD_KEY: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    ":",
    env!("CODESCOUT_GIT_SHA"),
    ":",
    env!("CODESCOUT_GIT_DIRTY")
);
const RACY_GUARD: Duration = Duration::from_secs(2);

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct FileStamp {
    pub len: u64,
    pub mtime_sec: i64,
    pub mtime_nsec: u32,
    #[cfg(unix)]
    pub ctime_sec: i64,
    #[cfg(unix)]
    pub ctime_nsec: u32,
    #[cfg(unix)]
    pub dev: u64,
    #[cfg(unix)]
    pub ino: u64,
}

pub(super) enum StampLookup {
    Regular(FileStamp),
    Missing,
    Bypass,
}

impl FileStamp {
    /// Inspect `path` without following a leaf symlink. Regular non-symlink files yield
    /// [`StampLookup::Regular`]; missing paths yield [`StampLookup::Missing`]; symlinks,
    /// directories, and other errors yield [`StampLookup::Bypass`] so the caller falls through to
    /// the read door.
    pub(super) fn of_regular(path: &Path) -> StampLookup {
        let meta = match std::fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return StampLookup::Missing,
            Err(_) => return StampLookup::Bypass,
        };
        if meta.file_type().is_symlink() || !meta.file_type().is_file() {
            return StampLookup::Bypass;
        }
        let Ok(modified) = meta.modified() else {
            return StampLookup::Bypass;
        };
        let (mtime_sec, mtime_nsec) = system_time_parts(modified);

        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            StampLookup::Regular(FileStamp {
                len: meta.len(),
                mtime_sec,
                mtime_nsec,
                ctime_sec: meta.ctime(),
                ctime_nsec: u32::try_from(meta.ctime_nsec()).unwrap_or(0),
                dev: meta.dev(),
                ino: meta.ino(),
            })
        }
        #[cfg(not(unix))]
        {
            StampLookup::Regular(FileStamp {
                len: meta.len(),
                mtime_sec,
                mtime_nsec,
            })
        }
    }

    fn mtime_as_parts(&self) -> (i64, u32) {
        (self.mtime_sec, self.mtime_nsec)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum CachedCut {
    Hash(String),
    Gone(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct CachedFile {
    stamp: FileStamp,
    cuts: BTreeMap<String, CachedCut>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CacheDisk {
    version: u32,
    build_key: String,
    written_sec: i64,
    written_nsec: u32,
    files: BTreeMap<String, CachedFile>,
}

impl CacheDisk {
    fn empty() -> Self {
        CacheDisk {
            version: CACHE_FORMAT_VERSION,
            build_key: BUILD_KEY.to_string(),
            written_sec: 0,
            written_nsec: 0,
            files: BTreeMap::new(),
        }
    }
}

pub(super) struct AnchorHashCache {
    path: Option<PathBuf>,
    now: (i64, u32),
    disk: CacheDisk,
    dirty: bool,
}

impl AnchorHashCache {
    pub(super) fn load(path: Option<PathBuf>, now: SystemTime) -> Self {
        let now_parts = system_time_parts(now);
        let disk = path
            .as_deref()
            .and_then(read_cache_file)
            .filter(|d| d.version == CACHE_FORMAT_VERSION && d.build_key == BUILD_KEY)
            .unwrap_or_else(CacheDisk::empty);
        AnchorHashCache {
            path,
            now: now_parts,
            disk,
            dirty: false,
        }
    }

    /// Look up a previously cached cut for `(rel_path, target_key)` if `stamp` matches and is
    /// strictly older than the racy-file guard relative to both `written_at` and `now`.
    pub(super) fn get(
        &self,
        rel_path: &str,
        stamp: &FileStamp,
        target_key: &str,
    ) -> Option<CachedCut> {
        let entry = self.disk.files.get(rel_path)?;
        if entry.stamp != *stamp {
            return None;
        }
        let written = (self.disk.written_sec, self.disk.written_nsec);
        let reference = written.min(self.now);
        if !is_older_than_guard(stamp.mtime_as_parts(), reference) {
            return None;
        }
        entry.cuts.get(target_key).cloned()
    }

    /// Record a freshly computed cut for `(rel_path, stamp, target_key)`.
    pub(super) fn insert(
        &mut self,
        rel_path: &str,
        stamp: FileStamp,
        target_key: String,
        cut: CachedCut,
    ) {
        if self.path.is_none() {
            return;
        }
        let entry = self
            .disk
            .files
            .entry(rel_path.to_string())
            .or_insert_with(|| CachedFile {
                stamp: stamp.clone(),
                cuts: BTreeMap::new(),
            });
        if entry.stamp != stamp {
            entry.stamp = stamp;
            entry.cuts.clear();
        }
        let changed = entry.cuts.get(&target_key) != Some(&cut);
        if changed {
            entry.cuts.insert(target_key, cut);
            self.dirty = true;
        }
    }

    /// Persist updates atomically when any new cut was recorded. Errors are ignored because the
    /// cache is purely advisory.
    pub(super) fn flush(&mut self) {
        if !self.dirty {
            return;
        }
        let Some(path) = self.path.as_deref() else {
            return;
        };
        let (sec, nsec) = system_time_parts(SystemTime::now());
        self.disk.version = CACHE_FORMAT_VERSION;
        self.disk.build_key = BUILD_KEY.to_string();
        self.disk.written_sec = sec;
        self.disk.written_nsec = nsec;
        if write_cache_file(path, &self.disk).is_ok() {
            self.dirty = false;
        }
    }
}

/// Canonical, collision-free key for an [`AnchorTarget`] inside its file's cache entry.
pub(super) fn target_cache_key(t: &AnchorTarget) -> String {
    match t {
        AnchorTarget::File { .. } => "file".to_string(),
        AnchorTarget::Symbol {
            name_path, scope, ..
        } => format!("symbol|{}|{name_path}", scope.as_str()),
        AnchorTarget::Heading { heading, .. } => format!("heading|{heading}"),
        AnchorTarget::Segment { name, .. } => format!("segment|{name}"),
    }
}

/// Per-checkout cache path under `<resident_repo_root>/anchor-cache/<checkout_hash>.json`.
///
/// Returns `None` when the checkout is not a git repo, when the resident cache root cannot be
/// resolved, or in tests / temp-dir checkouts where `CODESCOUT_RESIDENT_ROOT` is not explicitly
/// set (so ephemeral test repositories never litter the operator's cache directory).
pub(super) fn default_cache_path(root: &Path) -> Option<PathBuf> {
    let explicit_resident =
        std::env::var_os("CODESCOUT_RESIDENT_ROOT").is_some_and(|v| !v.is_empty());
    if cfg!(test) && !explicit_resident {
        return None;
    }
    if !explicit_resident && is_under_temp_dir(root) {
        return None;
    }
    let repo_root = resident::resident_repo_root(root).ok()?;
    let canonical = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let digest = hex::encode(Sha256::digest(canonical.to_string_lossy().as_bytes()));
    Some(
        repo_root
            .join("anchor-cache")
            .join(format!("{}.json", &digest[..16])),
    )
}

fn is_under_temp_dir(root: &Path) -> bool {
    let tmp = std::env::temp_dir();
    let tmp_real = std::fs::canonicalize(&tmp).unwrap_or(tmp);
    let root_real = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    root_real.starts_with(&tmp_real)
}

fn read_cache_file(path: &Path) -> Option<CacheDisk> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_cache_file(path: &Path, disk: &CacheDisk) -> std::io::Result<()> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    std::fs::create_dir_all(parent)?;
    let bytes = serde_json::to_vec(disk)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".anchor-cache.{}.{seq}.tmp", std::process::id()));
    if let Err(e) = std::fs::write(&tmp, &bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    let renamed = std::fs::rename(&tmp, path).or_else(|_| {
        let _ = std::fs::remove_file(path);
        std::fs::rename(&tmp, path)
    });
    if renamed.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    renamed
}

fn system_time_parts(t: SystemTime) -> (i64, u32) {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => (
            i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
            d.subsec_nanos(),
        ),
        Err(e) => {
            let d = e.duration();
            let secs = i64::try_from(d.as_secs()).unwrap_or(i64::MAX);
            if d.subsec_nanos() == 0 {
                (-secs, 0)
            } else {
                (-secs - 1, 1_000_000_000 - d.subsec_nanos())
            }
        }
    }
}

/// Whether `mtime` is strictly older than `reference - RACY_GUARD`.
fn is_older_than_guard(mtime: (i64, u32), reference: (i64, u32)) -> bool {
    let guard_secs = i64::try_from(RACY_GUARD.as_secs()).unwrap_or(2);
    let cutoff = (reference.0.saturating_sub(guard_secs), reference.1);
    mtime < cutoff
}

#[cfg(test)]
mod tests {
    use super::*;

    fn old_stamp() -> FileStamp {
        FileStamp {
            len: 42,
            mtime_sec: 1_700_000_000,
            mtime_nsec: 123,
            #[cfg(unix)]
            ctime_sec: 1_700_000_000,
            #[cfg(unix)]
            ctime_nsec: 123,
            #[cfg(unix)]
            dev: 1,
            #[cfg(unix)]
            ino: 2,
        }
    }

    #[test]
    fn round_trip_hits_older_file_and_misses_changed_stamp() {
        let dir = tempfile::tempdir().unwrap();
        let cache_path = dir.path().join("anchor-cache/test.json");
        let stamp = old_stamp();

        let mut writer = AnchorHashCache::load(Some(cache_path.clone()), SystemTime::now());
        writer.insert(
            "src/a.rs",
            stamp.clone(),
            "symbol|full|alpha".to_string(),
            CachedCut::Hash("a".repeat(64)),
        );
        writer.flush();

        let reader = AnchorHashCache::load(Some(cache_path), SystemTime::now());
        assert_eq!(
            reader.get("src/a.rs", &stamp, "symbol|full|alpha"),
            Some(CachedCut::Hash("a".repeat(64)))
        );

        let mut changed = stamp;
        changed.len += 1;
        assert_eq!(reader.get("src/a.rs", &changed, "symbol|full|alpha"), None);
    }

    #[test]
    fn racy_file_guard_refuses_recently_modified_file() {
        let dir = tempfile::tempdir().unwrap();
        let cache_path = dir.path().join("cache.json");
        let now = SystemTime::now();
        let (sec, nsec) = system_time_parts(now);
        let fresh_stamp = FileStamp {
            len: 10,
            mtime_sec: sec,
            mtime_nsec: nsec,
            #[cfg(unix)]
            ctime_sec: sec,
            #[cfg(unix)]
            ctime_nsec: nsec,
            #[cfg(unix)]
            dev: 1,
            #[cfg(unix)]
            ino: 9,
        };

        let mut writer = AnchorHashCache::load(Some(cache_path.clone()), now);
        writer.insert(
            "src/recent.rs",
            fresh_stamp.clone(),
            "file".to_string(),
            CachedCut::Hash("b".repeat(64)),
        );
        writer.flush();

        // Reading immediately after write must refuse the hit because mtime is within RACY_GUARD.
        let reader = AnchorHashCache::load(Some(cache_path.clone()), now);
        assert_eq!(reader.get("src/recent.rs", &fresh_stamp, "file"), None);

        // Once both the write timestamp and `now` are > RACY_GUARD after mtime, it hits.
        let later = now + RACY_GUARD + Duration::from_secs(2);
        let mut disk = read_cache_file(&cache_path).unwrap();
        let (later_sec, later_nsec) = system_time_parts(later);
        disk.written_sec = later_sec;
        disk.written_nsec = later_nsec;
        write_cache_file(&cache_path, &disk).unwrap();

        let reader_later = AnchorHashCache::load(Some(cache_path), later);
        assert_eq!(
            reader_later.get("src/recent.rs", &fresh_stamp, "file"),
            Some(CachedCut::Hash("b".repeat(64)))
        );
    }

    #[test]
    fn mismatched_build_key_or_corrupt_file_starts_empty() {
        let dir = tempfile::tempdir().unwrap();
        let cache_path = dir.path().join("cache.json");
        let stamp = old_stamp();

        std::fs::write(&cache_path, "{not valid json").unwrap();
        let reader = AnchorHashCache::load(Some(cache_path.clone()), SystemTime::now());
        assert_eq!(reader.get("src/a.rs", &stamp, "file"), None);

        let mut stale = CacheDisk::empty();
        stale.build_key = "0.0.0:deadbeef:false".to_string();
        stale.written_sec = 1_800_000_000;
        stale.files.insert(
            "src/a.rs".to_string(),
            CachedFile {
                stamp: stamp.clone(),
                cuts: BTreeMap::from([("file".to_string(), CachedCut::Hash("c".repeat(64)))]),
            },
        );
        write_cache_file(&cache_path, &stale).unwrap();

        let reader = AnchorHashCache::load(Some(cache_path), SystemTime::now());
        assert_eq!(reader.get("src/a.rs", &stamp, "file"), None);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_bypasses_stamp_lookup() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real.rs");
        let link = dir.path().join("link.rs");
        std::fs::write(&real, "fn x() {}\n").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        assert!(matches!(
            FileStamp::of_regular(&real),
            StampLookup::Regular(_)
        ));
        assert!(matches!(FileStamp::of_regular(&link), StampLookup::Bypass));
        assert!(matches!(
            FileStamp::of_regular(&dir.path().join("nope.rs")),
            StampLookup::Missing
        ));
    }
}
