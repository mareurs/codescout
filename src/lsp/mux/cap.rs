//! A cap on the language servers of one language that run on this machine at the same time.
//!
//! `LspManager` bounds the clients of ONE codescout process; every session and every linked worktree
//! brings its own, so nothing bounded the machine. The muxes' lock files are the registry: a mux
//! holds the flock of its lock file for its whole life, the file names its PID, and the mux sets the
//! file's mtime at each client message ([`super::process`]). A mux that starts at the cap stops the
//! servers that were unused for longest. Their clients start them again at their next call.
//!
//! The cap is soft: a server used within [`MIN_IDLE`] is never stopped, so a call always gets its
//! server and the count can pass the cap while all are in use.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use fs4::fs_std::FileExt;
use tracing::{info, warn};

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

/// A server used within this time is not stopped. Longer than the 60 s a tool call may take, so no
/// request in flight is cut.
// cap-class: NOT_A_CAP — a protection window for eviction; no tool result depends on it
const MIN_IDLE: Duration = Duration::from_secs(120);

/// A running mux, read from its lock file.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LiveMux {
    lock_path: PathBuf,
    /// `None` for a mux that has its lock and has not written its PID yet.
    pid: Option<i32>,
    idle: Duration,
}

/// The cap for `language`, or `None` for a language without one. Only `rust-analyzer` was measured.
fn server_cap(language: &str) -> Option<usize> {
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
/// A held flock is what makes a mux live: the file of one that ended stays. The probe takes a free
/// lock for an instant, as `claim_mux_lock` does, and a mux that starts in that instant tries again
/// (`MUX_LOCK_GRACE` in [`super::process`]).
fn other_live_muxes(lock_path: &Path) -> Vec<LiveMux> {
    let entries = lock_path.parent().map(std::fs::read_dir);
    let Some(Ok(entries)) = entries else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path != lock_path && language_of(path) == language_of(lock_path))
        .filter_map(|path| {
            let file = File::options().read(true).write(true).open(&path).ok()?;
            if file.try_lock_exclusive().is_ok() {
                return None;
            }
            let modified = file.metadata().and_then(|m| m.modified()).ok()?;
            Some(LiveMux {
                pid: std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|text| text.trim().parse().ok()),
                // A time in the future (the clock was set back) reads as "used now".
                idle: modified.elapsed().unwrap_or_default(),
                lock_path: path,
            })
        })
        .collect()
}

/// The muxes to stop so that one more server fits under `cap`, the longest unused first.
fn victims(mut live: Vec<LiveMux>, cap: usize) -> Vec<LiveMux> {
    let surplus = (live.len() + 1).saturating_sub(cap);
    live.retain(|mux| mux.idle >= MIN_IDLE);
    live.sort_by_key(|mux| std::cmp::Reverse(mux.idle));
    live.truncate(surplus);
    live
}

/// Whether a server for `workspace_root` can run without a stop of another one: it runs already, or
/// the cap leaves room. The pre-warm asks this, because a warm-up nobody asked for must not stop a
/// server that a session used.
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
    let runs = File::options()
        .write(true)
        .open(lock_path)
        .is_ok_and(|file| file.try_lock_exclusive().is_err());
    runs || other_live_muxes(lock_path).len() < cap
}

/// Make room for the server of the mux that holds `lock_path`: called once, before it starts.
pub(super) fn make_room(lock_path: &Path) {
    if let Some(cap) = language_of(lock_path).and_then(server_cap) {
        make_room_under(lock_path, cap);
    }
}

fn make_room_under(lock_path: &Path, cap: usize) {
    let live = other_live_muxes(lock_path);
    let running = live.len();
    let victims = victims(live, cap);
    if running + 1 > cap + victims.len() {
        warn!("{running} language servers run beside this one, over the cap of {cap}: the rest were used in the last {} s", MIN_IDLE.as_secs());
    }
    for mux in victims {
        let Some(pid) = mux.pid.filter(|pid| is_mux_of(*pid, &mux.lock_path)) else {
            warn!("no mux to stop behind {}", mux.lock_path.display());
            continue;
        };
        info!(
            "stopping the mux {pid}, unused for {} s: the cap is {cap} servers",
            mux.idle.as_secs()
        );
        // SAFETY: `kill` takes plain integers. The mux answers SIGTERM by ending its server and
        // removing its socket (`process::run`).
        unsafe { libc::kill(pid, libc::SIGTERM) };
    }
}

/// Whether `pid` is the mux of `lock_path`, which its command line names. A lock file keeps the PID
/// of a mux that was killed, and a client that probes that lock holds it for an instant.
fn is_mux_of(pid: i32, lock_path: &Path) -> bool {
    let Some(name) = lock_path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    pid > 1
        && Command::new("ps")
            .args(["-ww", "-o", "args=", "-p", &pid.to_string()])
            .output()
            .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Stdio};
    use std::time::SystemTime;

    const GIB: u64 = 1024 * 1024;

    fn lock_name(language: &str, n: u32) -> String {
        format!("codescout-{language}-mux-{n:016x}.lock")
    }

    fn mux(n: u32, idle_secs: u64) -> LiveMux {
        LiveMux {
            lock_path: PathBuf::from(lock_name("rust", n)),
            pid: Some(n as i32),
            idle: Duration::from_secs(idle_secs),
        }
    }

    /// A lock file whose flock this process holds until the returned handle drops.
    fn held(dir: &Path, name: &str, content: &str, idle: Duration) -> File {
        let path = dir.join(name);
        std::fs::write(&path, content).unwrap();
        let file = File::options().write(true).open(path).unwrap();
        file.lock_exclusive().unwrap();
        file.set_modified(SystemTime::now() - idle).unwrap();
        file
    }

    /// A process with the mux's shape: it holds the flock of `lock` and names it on its command line.
    fn fake_mux(lock: &Path, idle: Duration) -> Child {
        let mut child = Command::new("python3")
            .args([
                "-c",
                "import fcntl, os, sys, time\n\
                 f = open(sys.argv[1], 'w')\n\
                 fcntl.flock(f, fcntl.LOCK_EX)\n\
                 f.write(f'{os.getpid()}\\n'); f.flush()\n\
                 print('held', flush=True)\n\
                 time.sleep(60)",
            ])
            .arg(lock)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        std::io::BufRead::read_line(
            &mut std::io::BufReader::new(child.stdout.take().unwrap()),
            &mut line,
        )
        .unwrap();
        assert_eq!(line, "held\n");
        File::options()
            .write(true)
            .open(lock)
            .unwrap()
            .set_modified(SystemTime::now() - idle)
            .unwrap();
        child
    }

    /// Whether `child` ends within `limit`.
    fn ends_within(child: &mut Child, limit: Duration) -> bool {
        let deadline = std::time::Instant::now() + limit;
        while std::time::Instant::now() < deadline {
            if child.try_wait().unwrap().is_some() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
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
    fn the_longest_unused_server_goes_first_and_only_as_many_as_needed() {
        let live = vec![mux(1, 300), mux(2, 900), mux(3, 600)];
        assert_eq!(victims(live.clone(), 4), vec![], "a fourth server fits");
        assert_eq!(victims(live.clone(), 3), vec![mux(2, 900)]);
        assert_eq!(victims(live, 2), vec![mux(2, 900), mux(3, 600)]);
    }

    #[test]
    fn a_server_in_use_is_kept_even_above_the_cap() {
        let live = vec![mux(1, 5), mux(2, 119), mux(3, 121)];
        assert_eq!(victims(live, 1), vec![mux(3, 121)]);
    }

    #[test]
    fn only_a_held_lock_of_the_same_language_counts() {
        let dir = tempfile::tempdir().unwrap();
        let own = dir.path().join(lock_name("rust", 0));
        let _own = held(dir.path(), &lock_name("rust", 0), "10\n", Duration::ZERO);
        let _a = held(
            dir.path(),
            &lock_name("rust", 1),
            "11\n",
            Duration::from_secs(300),
        );
        let _starting = held(dir.path(), &lock_name("rust", 2), "", Duration::ZERO);
        let _kotlin = held(dir.path(), &lock_name("kotlin", 3), "13\n", Duration::ZERO);
        // The file of a mux that ended stays, and nobody holds it.
        std::fs::write(dir.path().join(lock_name("rust", 4)), "14\n").unwrap();

        let mut live = other_live_muxes(&own);
        live.sort_by_key(|m| m.lock_path.clone());
        assert_eq!(
            live.iter().map(|m| m.pid).collect::<Vec<_>>(),
            [Some(11), None]
        );
        assert!(live[0].idle >= Duration::from_secs(299), "{:?}", live[0]);
        assert!(live[1].idle < Duration::from_secs(60), "{:?}", live[1]);
    }

    #[test]
    fn a_running_server_has_room_and_a_new_one_only_below_the_cap() {
        let dir = tempfile::tempdir().unwrap();
        let _a = held(dir.path(), &lock_name("rust", 1), "11\n", Duration::ZERO);
        let _b = held(dir.path(), &lock_name("rust", 2), "12\n", Duration::ZERO);
        let new = dir.path().join(lock_name("rust", 3));
        assert!(room_under(&new, 3));
        assert!(!room_under(&new, 2));
        assert!(!new.exists(), "the question creates no lock file");
        let running = dir.path().join(lock_name("rust", 1));
        assert!(room_under(&running, 1), "it runs already");
    }

    #[test]
    fn the_unused_mux_is_stopped_and_the_used_one_runs_on() {
        let dir = tempfile::tempdir().unwrap();
        let mut unused = fake_mux(
            &dir.path().join(lock_name("rust", 1)),
            Duration::from_secs(600),
        );
        let mut used = fake_mux(&dir.path().join(lock_name("rust", 2)), Duration::ZERO);
        make_room_under(&dir.path().join(lock_name("rust", 3)), 1);
        let unused_ended = ends_within(&mut unused, Duration::from_secs(10));
        let used_ended = ends_within(&mut used, Duration::from_millis(300));
        let _ = (unused.kill(), unused.wait(), used.kill(), used.wait());
        assert!(unused_ended, "the mux unused for 10 minutes must stop");
        assert!(!used_ended, "the mux in use must run on, above the cap too");
    }

    /// A lock file keeps the PID of a mux that was killed, and the system gives that number out again.
    #[test]
    fn a_process_that_is_not_the_mux_of_the_lock_is_never_signalled() {
        let dir = tempfile::tempdir().unwrap();
        let mut stranger = Command::new("sleep").arg("60").spawn().unwrap();
        let _lock = held(
            dir.path(),
            &lock_name("rust", 1),
            &format!("{}\n", stranger.id()),
            Duration::from_secs(600),
        );
        make_room_under(&dir.path().join(lock_name("rust", 2)), 1);
        let ended = ends_within(&mut stranger, Duration::from_millis(500));
        let _ = (stranger.kill(), stranger.wait());
        assert!(!ended);
    }
}
