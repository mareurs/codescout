//! Session liveness: whether a session is running, as the session registry and the running
//! processes tell it.
//!
//! The flush, the pending view and the record step ask it; a change here changes all of them.

use std::collections::HashMap;
#[cfg(any(target_os = "linux", all(test, unix)))]
use std::io::Read;
#[cfg(any(target_os = "linux", all(test, unix)))]
use std::path::Path;
use std::path::PathBuf;

use super::Session;
use crate::librarian::session_registry::{
    default_profile_dirs, ClaimLiveness, RealProcProbe, SessionRegistry,
};

/// Whether a session is running, as the session registry tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Liveness {
    Live {
        pid: i64,
    },
    Dead,
    /// The registries searched here do not know the session.
    Unknown,
}

/// The [`Liveness`] of a registry answer: `UnresolvableHere` is `Unknown`.
pub fn liveness_of(claim: &ClaimLiveness) -> Liveness {
    match claim {
        ClaimLiveness::Live { pid, .. } => Liveness::Live { pid: *pid },
        ClaimLiveness::Dead { .. } => Liveness::Dead,
        ClaimLiveness::UnresolvableHere { .. } => Liveness::Unknown,
    }
}

/// The liveness of a session id: as the registry of the `.claude*/sessions` folders under `home`
/// tells it (`None`: no registry), and for a session that registry does not know, `Live` when a
/// process of its harness holds its lock open ([`lock_live_sessions_in`]). A Codex owner
/// ([`Session::codex_root`]) is never in that registry, so only the processes are asked for it. The
/// registry is read on the first question, and the processes on the first question it cannot
/// answer, so a caller that never asks reads neither.
pub(crate) fn liveness_from(home: Option<PathBuf>) -> Box<dyn Fn(&str) -> Liveness + Send + Sync> {
    liveness_with(home, lock_live_sessions)
}

/// [`liveness_from`] with the read of the sessions that hold a lock given.
pub(crate) fn liveness_with(
    home: Option<PathBuf>,
    lock_scan: impl Fn() -> HashMap<String, i64> + Send + Sync + 'static,
) -> Box<dyn Fn(&str) -> Liveness + Send + Sync> {
    let registry: std::sync::OnceLock<Option<SessionRegistry>> = std::sync::OnceLock::new();
    let locks: std::sync::OnceLock<HashMap<String, i64>> = std::sync::OnceLock::new();
    Box::new(move |sid: &str| {
        if Session::codex_root(sid).is_none() {
            let loaded = registry.get_or_init(|| {
                home.as_ref()
                    .map(|home| SessionRegistry::load(&default_profile_dirs(home)))
            });
            let claimed = match loaded {
                Some(r) => liveness_of(&r.resolve(sid, &RealProcProbe)),
                None => Liveness::Unknown,
            };
            if claimed != Liveness::Unknown {
                return claimed;
            }
        }
        match locks.get_or_init(&lock_scan).get(sid) {
            Some(pid) => Liveness::Live { pid: *pid },
            None => Liveness::Unknown,
        }
    })
}

/// The live Antigravity CLI and Codex sessions of this machine: owner id to process id. Only Linux
/// has a `/proc` to read; elsewhere the map is empty.
fn lock_live_sessions() -> HashMap<String, i64> {
    #[cfg(target_os = "linux")]
    {
        lock_live_sessions_in(Path::new("/proc"))
    }
    #[cfg(not(target_os = "linux"))]
    {
        HashMap::new()
    }
}

// cap-class: NOT_A_CAP — a bound on the read of one command line, of which only argv[0] is used
#[cfg(any(target_os = "linux", all(test, unix)))]
const CMDLINE_READ_MAX: u64 = 64 * 1024;

/// A harness whose process keeps `<folder>/<session id>.lock` open while the session runs.
#[cfg(any(target_os = "linux", all(test, unix)))]
struct LockHolder {
    folder: &'static str,
    /// What codescout puts before the session id in the owner id.
    owner_prefix: &'static str,
}

/// The Antigravity CLI holds `<data dir>/presence/<conversation id>.lock`.
#[cfg(any(target_os = "linux", all(test, unix)))]
const AGY: LockHolder = LockHolder {
    folder: "presence",
    owner_prefix: "",
};

/// Codex (its app server, or a TUI that runs the thread itself) holds
/// `$CODEX_HOME/thread-writer-locks/<thread id>.lock`.
#[cfg(any(target_os = "linux", all(test, unix)))]
const CODEX: LockHolder = LockHolder {
    folder: "thread-writer-locks",
    owner_prefix: crate::librarian::lifecycle::resident::CODEX_BATCH_PREFIX,
};

/// The sessions that the processes under `proc_root` hold a lock of ([`LockHolder`]), as owner id to
/// process id. The file can stay on disk after the session, so only an open descriptor counts. A
/// process that cannot be read, or that ends during the scan, is passed over. Two holders of one
/// session give the lowest pid.
#[cfg(any(target_os = "linux", all(test, unix)))]
pub(super) fn lock_live_sessions_in(proc_root: &Path) -> HashMap<String, i64> {
    let mut live = HashMap::new();
    let Ok(processes) = std::fs::read_dir(proc_root) else {
        return live;
    };
    for process in processes.filter_map(Result::ok) {
        let Some(pid) = process
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<i64>().ok())
        else {
            continue;
        };
        let Some(holder) = lock_holder(&process.path()) else {
            continue;
        };
        let Ok(descriptors) = std::fs::read_dir(process.path().join("fd")) else {
            continue;
        };
        for target in descriptors
            .filter_map(Result::ok)
            .filter_map(|fd| std::fs::read_link(fd.path()).ok())
        {
            if let Some(sid) = lock_id(&target, holder.folder) {
                live.entry(format!("{}{sid}", holder.owner_prefix))
                    .and_modify(|held: &mut i64| *held = (*held).min(pid))
                    .or_insert(pid);
            }
        }
    }
    live
}

/// The harness of the process of the `/proc` folder `process`, by the basename of its `argv[0]`:
/// `codex`, or `agy` and `agy.<suffix>` (an update renames a running binary).
#[cfg(any(target_os = "linux", all(test, unix)))]
fn lock_holder(process: &Path) -> Option<LockHolder> {
    let mut cmdline = Vec::new();
    let read = std::fs::File::open(process.join("cmdline"))
        .and_then(|file| file.take(CMDLINE_READ_MAX).read_to_end(&mut cmdline));
    read.ok()?;
    let argv0 = cmdline.split(|b| *b == 0).next().unwrap_or_default();
    let name = argv0.rsplit(|b| *b == b'/').next().unwrap_or_default();
    if name == b"codex" {
        Some(CODEX)
    } else if name == b"agy" || name.starts_with(b"agy.") {
        Some(AGY)
    } else {
        None
    }
}

/// The session id of the lock at `target`, the target of an open descriptor: `…/<folder>/<id>.lock`,
/// and not a removed file.
#[cfg(any(target_os = "linux", all(test, unix)))]
fn lock_id(target: &Path, folder: &str) -> Option<String> {
    let path = target.to_str()?;
    if path.ends_with(" (deleted)") || target.parent()?.file_name()? != folder {
        return None;
    }
    let sid = target.file_name()?.to_str()?.strip_suffix(".lock")?;
    crate::librarian::lifecycle::resident::check_session_id(sid)
        .ok()
        .map(|()| sid.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SID: &str = "00000000-1111-2222-3333-444444444444";

    /// A fake `/proc` entry: `<proc>/<pid>/cmdline` holding `argv`, and one `fd/<n>` symlink per
    /// target.
    #[cfg(unix)]
    fn proc_entry(proc: &Path, pid: i64, argv: &[&str], fds: &[&Path]) {
        let dir = proc.join(pid.to_string());
        std::fs::create_dir_all(dir.join("fd")).unwrap();
        let mut cmdline = argv.join("\0").into_bytes();
        cmdline.push(0);
        std::fs::write(dir.join("cmdline"), cmdline).unwrap();
        for (n, target) in fds.iter().enumerate() {
            std::os::unix::fs::symlink(target, dir.join("fd").join((n + 3).to_string())).unwrap();
        }
    }

    /// The liveness answers of a machine whose `/proc` is `proc` and that has no Claude registry.
    #[cfg(unix)]
    fn locks_only(proc: &Path) -> Box<dyn Fn(&str) -> Liveness + Send + Sync> {
        let proc = proc.to_path_buf();
        liveness_with(None, move || lock_live_sessions_in(&proc))
    }

    // mutation: match only the basename `agy` (drop the `agy.` prefix), or take the whole argv[0]
    // and not its basename.
    #[cfg(unix)]
    #[test]
    fn a_session_whose_presence_lock_an_agy_process_holds_is_live() {
        let tmp = tempfile::tempdir().unwrap();
        let proc = tmp.path().join("proc");
        let presence = tmp.path().join("presence");
        proc_entry(
            &proc,
            41,
            &["/usr/bin/agy", "--conversation", "x"],
            &[&presence.join(format!("{SID}.lock"))],
        );
        proc_entry(
            &proc,
            42,
            &["agy.1.old"],
            &[Path::new("/dev/null"), &presence.join("updated.lock")],
        );
        let live = locks_only(&proc);
        assert_eq!(live(SID), Liveness::Live { pid: 41 });
        assert_eq!(live("updated"), Liveness::Live { pid: 42 });
        assert_eq!(live("nobody"), Liveness::Unknown);
    }

    // mutation: skip the name check, take any `.lock` outside `presence/`, keep a ` (deleted)`
    // target, or read the lock files of the folder in place of the open descriptors.
    #[cfg(unix)]
    #[test]
    fn only_an_open_presence_lock_of_an_agy_process_makes_a_session_live() {
        let tmp = tempfile::tempdir().unwrap();
        let proc = tmp.path().join("proc");
        let presence = tmp.path().join("presence");
        std::fs::create_dir_all(&presence).unwrap();
        std::fs::write(presence.join("on-disk.lock"), "").unwrap();
        proc_entry(&proc, 41, &["/usr/bin/agy"], &[]);
        proc_entry(
            &proc,
            42,
            &["/usr/bin/cat", "agy"],
            &[&presence.join("other-process.lock")],
        );
        proc_entry(
            &proc,
            43,
            &["/usr/bin/agytool"],
            &[&presence.join("other-name.lock")],
        );
        proc_entry(
            &proc,
            44,
            &["/usr/bin/agy"],
            &[
                &tmp.path().join("locks/elsewhere.lock"),
                &presence.join("gone.lock (deleted)"),
                &presence.join("no-suffix"),
                &presence.join(".lock"),
            ],
        );
        // Not a process folder.
        proc_entry(&proc, 45, &["/usr/bin/agy"], &[&presence.join("self.lock")]);
        std::fs::rename(proc.join("45"), proc.join("self")).unwrap();
        let live = locks_only(&proc);
        for sid in [
            "on-disk",
            "other-process",
            "other-name",
            "elsewhere",
            "gone",
            "gone.lock (deleted)",
            "no-suffix",
            "",
            "self",
        ] {
            assert_eq!(live(sid), Liveness::Unknown, "{sid:?}");
        }
        assert!(lock_live_sessions_in(&proc).is_empty());
        assert!(lock_live_sessions_in(&tmp.path().join("no-proc")).is_empty());
    }

    // mutation: answer `Unknown` for every Codex owner, or key the map by the bare thread id.
    #[cfg(unix)]
    #[test]
    fn a_codex_session_whose_writer_lock_a_codex_process_holds_is_live() {
        let tmp = tempfile::tempdir().unwrap();
        let proc = tmp.path().join("proc");
        let locks = tmp.path().join("thread-writer-locks");
        proc_entry(
            &proc,
            51,
            &["/opt/codex/bin/codex", "app-server"],
            &[
                &locks.join(".coordination.lock"),
                &locks.join(format!("{SID}.lock")),
            ],
        );
        let live = locks_only(&proc);
        assert_eq!(live(&format!("_codex-{SID}")), Liveness::Live { pid: 51 });
        assert_eq!(live(SID), Liveness::Unknown, "a bare id is no Codex owner");
        assert_eq!(live("_codex-nobody"), Liveness::Unknown);
        assert_eq!(live("_codex-.coordination"), Liveness::Unknown);
    }

    // mutation: read either lock folder for either program, or match the program by a prefix.
    #[cfg(unix)]
    #[test]
    fn a_lock_counts_only_in_the_folder_of_the_program_that_holds_it() {
        let tmp = tempfile::tempdir().unwrap();
        let proc = tmp.path().join("proc");
        let locks = tmp.path().join("thread-writer-locks");
        let presence = tmp.path().join("presence");
        proc_entry(&proc, 51, &["codex"], &[&presence.join("a.lock")]);
        proc_entry(&proc, 52, &["agy"], &[&locks.join("b.lock")]);
        proc_entry(&proc, 53, &["codex-host"], &[&locks.join("c.lock")]);
        proc_entry(&proc, 54, &["cat", "codex"], &[&locks.join("d.lock")]);
        proc_entry(&proc, 55, &["codex"], &[&locks.join("e.lock (deleted)")]);
        let live = locks_only(&proc);
        for sid in ["a", "b", "c", "d", "e"] {
            assert_eq!(live(sid), Liveness::Unknown, "{sid}");
            assert_eq!(live(&format!("_codex-{sid}")), Liveness::Unknown, "{sid}");
        }
    }

    // mutation: keep the last pid seen for a session two processes hold.
    #[cfg(unix)]
    #[test]
    fn a_session_two_processes_hold_takes_the_lowest_pid() {
        let tmp = tempfile::tempdir().unwrap();
        let proc = tmp.path().join("proc");
        let lock = tmp.path().join("presence").join(format!("{SID}.lock"));
        for pid in [900, 7, 81] {
            proc_entry(&proc, pid, &["agy"], &[&lock]);
        }
        assert_eq!(lock_live_sessions_in(&proc).get(SID), Some(&7));
    }

    // mutation: give `liveness_from` an empty scan, or one that reads another folder than `/proc`.
    #[cfg(target_os = "linux")]
    #[test]
    fn liveness_from_reads_the_processes_of_this_machine() {
        use std::os::unix::process::CommandExt;
        let tmp = tempfile::tempdir().unwrap();
        let presence = tmp.path().join("presence");
        std::fs::create_dir_all(&presence).unwrap();
        let sid = "55555555-6666-7777-8888-999999999999";
        let lock = std::fs::File::create(presence.join(format!("{sid}.lock"))).unwrap();
        // A shell under the name `agy` that holds the lock open until its input ends.
        let mut agy = std::process::Command::new("sh")
            .arg0("agy")
            .args(["-c", "read line"])
            .stdin(std::process::Stdio::piped())
            .stdout(lock)
            .spawn()
            .unwrap();
        let answer = liveness_from(None)(sid);
        let pid = i64::from(agy.id());
        agy.kill().unwrap();
        agy.wait().unwrap();
        assert_eq!(answer, Liveness::Live { pid });
        assert_eq!(liveness_from(None)(sid), Liveness::Unknown);
    }

    // mutation: scan `/proc` before the Claude registry is asked, or on every question.
    #[test]
    fn processes_are_scanned_once_and_only_for_a_session_the_registry_does_not_know() {
        let home = tempfile::tempdir().unwrap();
        let sessions = home.path().join(".claude/sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        std::fs::write(
            sessions.join("1.json"),
            r#"{"pid": 999999999, "sessionId": "known"}"#,
        )
        .unwrap();
        let scans = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = scans.clone();
        let live = liveness_with(Some(home.path().to_path_buf()), move || {
            counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            HashMap::from([(SID.to_string(), 41)])
        });
        assert_eq!(live("known"), Liveness::Dead);
        assert_eq!(scans.load(std::sync::atomic::Ordering::Relaxed), 0);
        assert_eq!(live(SID), Liveness::Live { pid: 41 });
        assert_eq!(live("nobody"), Liveness::Unknown);
        assert_eq!(scans.load(std::sync::atomic::Ordering::Relaxed), 1);
    }

    // mutation: map `UnresolvableHere` to `Live` or `Dead`.
    #[test]
    fn liveness_of_maps_the_registry_answer() {
        use crate::librarian::session_registry::SessionRegistry;
        struct NoProc;
        impl crate::librarian::session_registry::ProcProbe for NoProc {
            fn starttime(&self, _: i64) -> Option<String> {
                None
            }
            fn socket_exists(&self, _: &str) -> bool {
                false
            }
        }
        let empty = SessionRegistry::load(&[]);
        assert_eq!(
            liveness_of(&empty.resolve("nobody", &NoProc)),
            Liveness::Unknown
        );
        let live = ClaimLiveness::Live {
            pid: 42,
            name: None,
            cwd: None,
            address: String::new(),
        };
        assert_eq!(liveness_of(&live), Liveness::Live { pid: 42 });
        let dead = ClaimLiveness::Dead {
            pid: 42,
            name: None,
            reason: crate::librarian::session_registry::DeadReason::ProcessGone,
        };
        assert_eq!(liveness_of(&dead), Liveness::Dead);
    }
}
