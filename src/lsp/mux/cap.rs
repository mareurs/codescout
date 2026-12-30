//! A cap on the language servers of one language that run on this machine at the same time.
//!
//! `LspManager` bounds the clients of ONE codescout process; every session and every linked worktree
//! brings its own, so nothing bounded the machine. The muxes' lock files are the registry: a mux
//! holds the flock of its lock file for its whole life, and sets the file's mtime at each client
//! message ([`super::process`]). Every mux looks at them on its watchdog tick, and ends itself when
//! the machine is over the cap and its server is among the longest unused. Its clients start it
//! again at their next call.
//!
//! The cap is soft: a server used within [`MIN_IDLE`] stays, so a call always gets its server, and
//! the count passes the cap until enough of them are unused.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use fs4::fs_std::FileExt;

/// RAM of the machine per allowed `rust-analyzer`, and the smallest cap it gives.
///
/// Measured 2026-12-30 on this repository (one crate of the largest size we have; a smaller project
/// takes less): a server holds 4.5 GiB after its load and 7.4 to 7.7 GiB after 30 `references`, and
/// gives its first answer 10 to 11 s after a start. Five of them beside the builds of other sessions
/// filled a 54 GiB machine, and `earlyoom` stopped three compiles. At this ratio that machine gets
/// 3: a replay of 10,174 recorded calls gave 30 more cold starts than no cap at all, 2 gave 114.
/// A wrong value costs cold starts or memory, never an answer. `CODESCOUT_LSP_MAX_RUST_SERVERS`
/// replaces it.
// cap-class: NOT_A_CAP — bounds processes; a call that finds the cap reached still starts its server
const RAM_KB_PER_SERVER: u64 = 16 * 1024 * 1024;
const MIN_SERVERS: usize = 2;

/// A server used within this time stays. Longer than one LSP request may take (30 s), so no request
/// in flight is cut.
// cap-class: NOT_A_CAP — a protection window for eviction; no tool result depends on it
const MIN_IDLE: Duration = Duration::from_secs(120);

/// A running mux: when its server was last used, and its lock file, which orders two equal times.
type LiveMux = (SystemTime, PathBuf);

/// The cap for `language`, or `None` for a language without one. Only `rust-analyzer` was measured.
pub(crate) fn server_cap(language: &str) -> Option<usize> {
    if language != "rust" {
        return None;
    }
    cap_from(
        std::env::var("CODESCOUT_LSP_MAX_RUST_SERVERS")
            .ok()
            .as_deref(),
        super::process::read_meminfo_kb("MemTotal:"),
    )
}

/// `setting` when it is a number (`0` means no cap), else the share of `ram_kb`. A machine whose RAM
/// cannot be read gets no cap.
fn cap_from(setting: Option<&str>, ram_kb: Option<u64>) -> Option<usize> {
    if let Some(cap) = setting.and_then(|s| s.trim().parse::<usize>().ok()) {
        return (cap > 0).then_some(cap);
    }
    ram_kb.map(|kb| ((kb / RAM_KB_PER_SERVER) as usize).max(MIN_SERVERS))
}

/// The language in a lock file name of `lock_path_for_workspace`, `codescout-<language>-mux-<hash>.lock`.
fn language_of(lock_path: &Path) -> Option<&str> {
    lock_path
        .file_name()?
        .to_str()?
        .strip_prefix("codescout-")?
        .strip_suffix(".lock")?
        .rsplit_once("-mux-")
        .map(|(language, _)| language)
}

/// The running muxes of `lock_path`'s language in its directory, without the one of `lock_path`.
///
/// A held flock is what makes a mux live: the file of one that ended stays.
fn other_live_muxes(lock_path: &Path) -> Vec<LiveMux> {
    let entries = lock_path.parent().map(std::fs::read_dir);
    let Some(Ok(entries)) = entries else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path != lock_path && language_of(path) == language_of(lock_path))
        .filter(|path| is_held(path))
        .filter_map(|path| Some((last_use(&path)?, path)))
        .collect()
}

/// Whether a mux holds `lock_path`. The probe takes a free lock for an instant, and SHARED, so that
/// two muxes that look at the same moment do not take each other for a third one. A mux that starts
/// in that instant tries again (`MUX_LOCK_GRACE` in [`super::process`]).
fn is_held(lock_path: &Path) -> bool {
    File::open(lock_path).is_ok_and(|file| FileExt::try_lock_shared(&file).is_err())
}

fn last_use(lock_path: &Path) -> Option<SystemTime> {
    std::fs::metadata(lock_path).ok()?.modified().ok()
}

/// Whether a server for `workspace_root` can run within the cap: it runs already, or there is room.
/// The pre-warm asks this, because a warm-up nobody asked for must not end a server that a session
/// used.
pub fn has_room(language: &str, workspace_root: &Path) -> bool {
    let Some(cap) = server_cap(language) else {
        return true;
    };
    match super::lock_path_for_workspace(language, workspace_root) {
        Ok(lock_path) => room_under(&lock_path, cap),
        Err(_) => true,
    }
}

fn room_under(lock_path: &Path, cap: usize) -> bool {
    is_held(lock_path) || other_live_muxes(lock_path).len() < cap
}

/// Whether the mux that holds `lock_path` must end, so that the machine comes back to its cap.
pub(super) fn is_surplus(lock_path: &Path) -> bool {
    language_of(lock_path)
        .and_then(server_cap)
        .is_some_and(|cap| is_surplus_under(lock_path, cap))
}

/// Every mux answers this for itself, with the same order for all of them, so exactly the surplus
/// ends. One that is ending holds its lock until its server is gone, and still counts.
fn is_surplus_under(lock_path: &Path, cap: usize) -> bool {
    let Some(own_use) = last_use(lock_path) else {
        return false;
    };
    // A time in the future (the clock was set back) reads as "used now".
    if own_use.elapsed().unwrap_or_default() < MIN_IDLE {
        return false;
    }
    let others = other_live_muxes(lock_path);
    let surplus = (others.len() + 1).saturating_sub(cap);
    let own = (own_use, lock_path.to_path_buf());
    others.iter().filter(|other| **other < own).count() < surplus
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024;

    /// The lock file `n` of `language`, last used `idle_secs` ago. This process holds its flock until
    /// the returned handle drops.
    fn held(dir: &Path, language: &str, n: u32, idle_secs: u64) -> (File, PathBuf) {
        let path = dir.join(format!("codescout-{language}-mux-{n:016x}.lock"));
        let file = File::create(&path).unwrap();
        file.lock_exclusive().unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(idle_secs))
            .unwrap();
        (file, path)
    }

    /// The muxes among `locks` that end at `cap`, by their place in the list.
    fn surplus(locks: &[(File, PathBuf)], cap: usize) -> Vec<usize> {
        (0..locks.len())
            .filter(|i| is_surplus_under(&locks[*i].1, cap))
            .collect()
    }

    #[test]
    fn the_cap_follows_the_ram_and_never_goes_below_two() {
        assert_eq!(cap_from(None, Some(8 * GIB)), Some(2));
        assert_eq!(cap_from(None, Some(32 * GIB)), Some(2));
        // The laptop the numbers were measured on: 56,012 MiB.
        assert_eq!(cap_from(None, Some(56_012 * 1024)), Some(3));
        assert_eq!(cap_from(None, Some(125 * GIB)), Some(7));
        assert_eq!(cap_from(None, None), None, "unknown RAM sets no cap");
    }

    #[test]
    fn the_setting_replaces_the_cap_and_zero_turns_it_off() {
        assert_eq!(cap_from(Some("1"), Some(125 * GIB)), Some(1));
        assert_eq!(cap_from(Some("9"), None), Some(9));
        assert_eq!(cap_from(Some("0"), Some(56 * GIB)), None);
        assert_eq!(
            cap_from(Some("many"), Some(56 * GIB)),
            Some(3),
            "a setting that is not a number is ignored"
        );
    }

    #[test]
    fn only_rust_has_a_cap() {
        assert_eq!(server_cap("kotlin"), None);
        assert_eq!(server_cap("typescript"), None);
    }

    #[test]
    fn the_language_is_read_from_the_name_that_the_mux_paths_have() {
        let lock = super::super::lock_path_for_workspace("rust", Path::new("/some/root")).unwrap();
        assert_eq!(language_of(&lock), Some("rust"));
        assert_eq!(language_of(Path::new("/run/other.lock")), None);
    }

    #[test]
    fn the_longest_unused_servers_end_and_only_as_many_as_needed() {
        let dir = tempfile::tempdir().unwrap();
        let locks = [300, 900, 600].map(|idle| held(dir.path(), "rust", idle as u32, idle));
        assert_eq!(surplus(&locks, 3), [0usize; 0]);
        assert_eq!(surplus(&locks, 2), [1]);
        assert_eq!(surplus(&locks, 1), [1, 2]);
    }

    #[test]
    fn a_server_in_use_stays_even_above_the_cap() {
        let dir = tempfile::tempdir().unwrap();
        let locks = [5, 110, 130].map(|idle| held(dir.path(), "rust", idle as u32, idle));
        assert_eq!(surplus(&locks, 1), [2]);
    }

    /// Two servers with one time must not both end, and must not both wait for the other.
    #[test]
    fn of_two_servers_with_the_same_last_use_one_ends() {
        let dir = tempfile::tempdir().unwrap();
        let locks = [1, 2].map(|n| held(dir.path(), "rust", n, 0));
        let then = SystemTime::now() - Duration::from_secs(600);
        for (file, _) in &locks {
            file.set_modified(then).unwrap();
        }
        assert_eq!(surplus(&locks, 1).len(), 1);
    }

    #[test]
    fn only_a_held_lock_of_the_same_language_counts() {
        let dir = tempfile::tempdir().unwrap();
        let locks = [held(dir.path(), "rust", 1, 600)];
        let _kotlin = held(dir.path(), "kotlin", 2, 0);
        // The file of a mux that ended stays, and nobody holds it.
        drop(held(dir.path(), "rust", 3, 0));
        assert_eq!(surplus(&locks, 1), [0usize; 0]);
        let _rust = held(dir.path(), "rust", 4, 0);
        assert_eq!(surplus(&locks, 1), [0]);
    }

    /// Two muxes look at the same moment: the probe of one is not a mux to the other.
    #[test]
    fn the_probe_of_another_mux_does_not_count() {
        let dir = tempfile::tempdir().unwrap();
        let locks = [held(dir.path(), "rust", 1, 600)];
        let (ended, path) = held(dir.path(), "rust", 2, 0);
        drop(ended);
        let probe = File::open(&path).unwrap();
        FileExt::try_lock_shared(&probe).unwrap();
        assert_eq!(surplus(&locks, 1), [0usize; 0]);
    }

    #[test]
    fn a_running_server_has_room_and_a_new_one_only_below_the_cap() {
        let dir = tempfile::tempdir().unwrap();
        let running = [1, 2].map(|n| held(dir.path(), "rust", n, 0));
        let new = dir.path().join("codescout-rust-mux-0000000000000003.lock");
        assert!(room_under(&new, 3));
        assert!(!room_under(&new, 2));
        assert!(!new.exists(), "the question creates no lock file");
        assert!(room_under(&running[0].1, 1), "it runs already");
    }
}
