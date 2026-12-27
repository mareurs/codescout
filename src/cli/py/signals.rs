//! What the runner does with SIGINT, SIGTERM and SIGHUP while it waits for a child: the script, or
//! an installer step of a setup.
//!
//! A terminal's Ctrl-C reaches the whole foreground process group, the child included, and
//! `run_command` kills the process group. A signal sent to the runner alone (a `kill <pid>`, a
//! supervisor's SIGTERM) would otherwise end the runner and leave the child running. So on unix,
//! while a child runs, the runner catches the three signals and sends each one that a process
//! sent it (`kill`) on to the child, the second and later ones too, then waits for the child to
//! end. A signal the kernel sent to the whole group (a terminal's Ctrl-C; Linux tells it by
//! `SI_KERNEL`) already reached the child and is not sent again. A hangup's SIGHUP goes from the
//! kernel to the session leader alone, so when the runner leads its session (`sh -c` and
//! `bash -c` exec one command, as under `ssh -t`) it sends that one on. The child
//! stays in the runner's process group, so the terminal's Ctrl-C still reaches it directly, once.
//! A `killpg` from another process is a `kill`, so the child gets that one twice. So does a
//! terminal's Ctrl-C that comes in the few instructions between `Watch::spawn` creating the child
//! and registering it: the group signal reached the child, and the runner has no way to tell it
//! came after the child existed. Elsewhere than
//! Linux every caught signal is sent on, and a terminal's Ctrl-C reaches the child twice.
//!
//! A runner that a signal reached keeps catching the three signals until it exits, because the
//! second copy of a group signal that a process sent (see above) may come after the child ended.
//!
//! The runner never escalates: a child that ignores or handles the signal and goes on running is
//! waited for, and is not killed with SIGKILL. A signal that the runner was started ignoring
//! (`nohup` ignores SIGHUP) stays ignored, and the child inherits it ignored, as a shell leaves it.
//!
//! Elsewhere [`Watch`] only waits.

use std::io;
use std::process::{Child, ExitStatus};

/// A run that a signal stopped: the runner exits `128 + signal` and says so on stderr
/// (`run.rs`). A setup step a signal stopped leaves no stamp: the stamp is removed before a setup
/// installs anything and written only when it finishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StoppedBySignal(pub i32);

impl std::fmt::Display for StoppedBySignal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "stopped by signal {}", self.0)
    }
}

impl std::error::Error for StoppedBySignal {}

/// The signals that reached the runner while it waited for one child.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Received {
    /// Bit `n` is signal `n`.
    mask: u64,
    /// The last one, `0` for none.
    last: i32,
}

impl Received {
    /// Whether `signal` reached the runner.
    pub(crate) fn contains(self, signal: i32) -> bool {
        (0..64).contains(&signal) && self.mask & (1 << signal) != 0
    }

    /// The last signal that reached the runner, if any did.
    pub(crate) fn last(self) -> Option<i32> {
        (self.last != 0).then_some(self.last)
    }
}

/// How a child that ended as `status` stops the run, if it does.
///
/// For the script: only when it was ended by a signal that reached the runner. A script that
/// handled the signal and exited gives its own exit code, which passes through.
pub(crate) fn script_stopped(status: ExitStatus, received: Received) -> Option<StoppedBySignal> {
    let signal = terminating_signal(status)?;
    received.contains(signal).then_some(StoppedBySignal(signal))
}

/// For a setup step: whenever a signal reached the runner, whatever the step's result, so that
/// the setup goes no further. The signal is the one that ended the step when it was one of those
/// that reached the runner, else the last that did.
pub(crate) fn step_stopped(status: ExitStatus, received: Received) -> Option<StoppedBySignal> {
    let last = received.last()?;
    let signal = terminating_signal(status)
        .filter(|signal| received.contains(*signal))
        .unwrap_or(last);
    Some(StoppedBySignal(signal))
}

/// The signal that ended `status`, on unix.
fn terminating_signal(status: ExitStatus) -> Option<i32> {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        status.signal()
    }
    #[cfg(not(unix))]
    {
        let _ = status;
        None
    }
}

/// Forwarding for one child: made before the child is spawned (so a signal that arrives while
/// it starts is kept and sent on as soon as it runs), told the child's pid once it runs
/// ([`Watch::child`]), and ended by [`Watch::wait`]. Dropped without a wait (a spawn that
/// failed), it puts the signal dispositions back.
pub(crate) struct Watch {
    #[cfg(unix)]
    inner: unix::Forwarding,
}

impl Watch {
    /// Starts catching the three signals (unix).
    pub(crate) fn start() -> Self {
        Watch {
            #[cfg(unix)]
            inner: unix::Forwarding::install(),
        }
    }

    /// Spawns the child with `spawn` and makes it the target of the signals from now on; a signal
    /// that came before is sent now. The spawn and the registration are one call, with nothing
    /// between: a kernel-sent signal that comes after the child exists reached it with its group
    /// and is not sent again, but one that comes before the registration is kept and sent on, so
    /// any work between the two (a thread to start, a pipe to take) lets a terminal's Ctrl-C
    /// reach the script twice.
    pub(crate) fn spawn(&self, spawn: impl FnOnce() -> io::Result<Child>) -> io::Result<Child> {
        let child = spawn()?;
        #[cfg(unix)]
        self.inner.watch(child.id());
        Ok(child)
    }

    /// Waits for `child` to end and reaps it, then stops forwarding. Returns its status and the
    /// signals that reached the runner meanwhile.
    pub(crate) fn wait(self, child: &mut Child) -> io::Result<(ExitStatus, Received)> {
        #[cfg(unix)]
        {
            let received = self.inner.wait(child)?;
            drop(self);
            child.wait().map(|status| (status, received))
        }
        #[cfg(not(unix))]
        {
            child.wait().map(|status| (status, Received::default()))
        }
    }
}

#[cfg(unix)]
mod unix {
    use std::io;
    use std::process::Child;
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering::SeqCst};

    use super::Received;

    /// The signals the runner sends on.
    const FORWARDED: [libc::c_int; 3] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP];

    /// The pid of the child the signals go to, `0` while there is none. Set only after the child
    /// is spawned, cleared before it is reaped, so a signal never goes to a pid that is free.
    static CHILD: AtomicI32 = AtomicI32::new(0);
    /// A signal that came while [`CHILD`] was `0`, for [`Forwarding::watch`] to send on.
    static PENDING: AtomicI32 = AtomicI32::new(0);
    /// Every signal that came, bit `n` for signal `n`.
    static MASK: AtomicU64 = AtomicU64::new(0);
    /// The last signal that came.
    static LAST: AtomicI32 = AtomicI32::new(0);
    /// Whether the runner leads its session (`getsid(0) == getpid()`), read when the handlers are
    /// installed: then a hangup's SIGHUP from the kernel reaches the runner alone.
    static LEADER: AtomicBool = AtomicBool::new(false);
    /// Held by every [`Forwarding`] while it lives, and by tests that read or set signal
    /// dispositions, in test builds. The handler state above is process-wide and
    /// [`Forwarding::install`] resets it, so tests that install forwarding or inspect
    /// dispositions must not overlap: one that did would zero another's [`MASK`] or overwrite its
    /// handler between setup and assertion.
    #[cfg(test)]
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[cfg(test)]
    thread_local! {
        /// Nesting depth of [`SerialGuard`] on the current thread, so a test holding the lock
        /// across setup and teardown can call [`Forwarding::install`] or [`Watch::start`] without
        /// deadlocking.
        static SERIAL_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// Re-entrant guard over [`SERIAL`] for the current thread.
    #[cfg(test)]
    struct SerialGuard {
        _guard: Option<std::sync::MutexGuard<'static, ()>>,
    }

    #[cfg(test)]
    impl SerialGuard {
        fn acquire() -> Self {
            SERIAL_DEPTH.with(|depth| {
                let n = depth.get();
                let guard = (n == 0).then(|| SERIAL.lock().unwrap_or_else(|e| e.into_inner()));
                depth.set(n + 1);
                Self { _guard: guard }
            })
        }
    }

    #[cfg(test)]
    impl Drop for SerialGuard {
        fn drop(&mut self) {
            SERIAL_DEPTH.with(|depth| depth.set(depth.get() - 1));
        }
    }

    /// The handler: records the signal and sends it on to the child, or leaves it pending when
    /// there is no child yet. Async-signal-safe: atomics, a read of `info` and `kill` only.
    ///
    /// Which signals the kernel sends ([`from_the_kernel`]), and to whom (Linux tty driver):
    ///
    /// - A terminal's Ctrl-C (SIGINT, and SIGQUIT, which is not caught here) goes to the
    ///   terminal's foreground process group, the child included.
    /// - When the session leader exits, the kernel sends SIGHUP to the foreground process group,
    ///   the child included.
    /// - A hangup sends SIGHUP to the session leader alone. When the runner leads its session
    ///   ([`LEADER`]: `sh -c` and `bash -c` exec a single command, so `ssh -t host codescout py
    ///   x.py` is this shape), the child gets nothing unless the runner sends it on, so such a
    ///   SIGHUP is treated as a `kill`.
    /// - The kernel sends no SIGTERM to a process group.
    ///
    /// A kernel-sent signal that reached the group is recorded and not sent again: the child gets
    /// it once, as it did without the runner. When there is no child yet, it may have been
    /// signalled before the child was forked, so it is kept pending, and [`Forwarding::watch`]
    /// sends it.
    ///
    /// Otherwise (a `kill` of the runner) the handler stores [`PENDING`] before it reads
    /// [`CHILD`], and [`Forwarding::watch`] stores [`CHILD`] before it takes [`PENDING`]:
    /// whichever runs second sees the other's write, and whoever takes [`PENDING`] first sends
    /// it, so each signal goes to the child once.
    extern "C" fn forward(
        signal: libc::c_int,
        info: *mut libc::siginfo_t,
        _context: *mut libc::c_void,
    ) {
        MASK.fetch_or(1 << (signal as u64 & 63), SeqCst);
        LAST.store(signal, SeqCst);
        let to_the_leader_alone = signal == libc::SIGHUP && LEADER.load(SeqCst);
        if from_the_kernel(info) && !to_the_leader_alone {
            if CHILD.load(SeqCst) == 0 {
                PENDING.store(signal, SeqCst);
            }
            return;
        }
        PENDING.store(signal, SeqCst);
        let pid = CHILD.load(SeqCst);
        if pid > 0 && PENDING.swap(0, SeqCst) != 0 {
            // SAFETY: `kill` is async-signal-safe; `pid` is the unreaped child.
            unsafe {
                libc::kill(pid, signal);
            }
        }
    }

    /// Whether the kernel sent the signal (`si_code == SI_KERNEL`, Linux): the terminal driver
    /// sends a Ctrl-C's SIGINT and a hangup's SIGHUP that way, to a whole process group. A
    /// `kill(2)` or `killpg(2)` from a process is `SI_USER`. Elsewhere the code that marks a
    /// terminal's signal differs, so every signal is forwarded there, and a terminal's Ctrl-C
    /// reaches the child twice.
    #[cfg(target_os = "linux")]
    fn from_the_kernel(info: *const libc::siginfo_t) -> bool {
        // SAFETY: with `SA_SIGINFO` the kernel passes a valid `siginfo_t` for the signal.
        !info.is_null() && unsafe { (*info).si_code } == libc::SI_KERNEL
    }

    /// [`from_the_kernel`] where `SI_KERNEL` is not known to mark a terminal's signal: never.
    #[cfg(not(target_os = "linux"))]
    fn from_the_kernel(_info: *const libc::siginfo_t) -> bool {
        false
    }

    /// The dispositions [`Forwarding::install`] replaced, put back on drop.
    pub(super) struct Forwarding {
        previous: Vec<(libc::c_int, libc::sigaction)>,
        /// Fields drop after [`Drop::drop`], so the lock is held until the dispositions are back.
        #[cfg(test)]
        _serial: SerialGuard,
    }

    impl Forwarding {
        /// Installs [`forward`] for each of [`FORWARDED`] that is not ignored. `SA_SIGINFO`, so
        /// the handler sees who sent the signal; `SA_RESTART`, so a read or a wait that the
        /// signal interrupts goes on. All three are blocked while the handler runs, so one
        /// handler never interrupts another between its store of [`PENDING`] and its read of
        /// [`CHILD`], where the outer signal would be lost.
        pub(super) fn install() -> Self {
            #[cfg(test)]
            let serial = SerialGuard::acquire();
            CHILD.store(0, SeqCst);
            PENDING.store(0, SeqCst);
            MASK.store(0, SeqCst);
            LAST.store(0, SeqCst);
            // SAFETY: `getsid(0)` and `getpid` take no pointers and cannot fail for the caller.
            LEADER.store(unsafe { libc::getsid(0) == libc::getpid() }, SeqCst);
            let mut previous = Vec::new();
            for signal in FORWARDED {
                // SAFETY: both structs are plain C data, zeroed then filled; a null new action
                // only reads the current one.
                unsafe {
                    let mut current: libc::sigaction = std::mem::zeroed();
                    if libc::sigaction(signal, std::ptr::null(), &mut current) != 0
                        || current.sa_sigaction == libc::SIG_IGN
                    {
                        continue;
                    }
                    let mut action: libc::sigaction = std::mem::zeroed();
                    action.sa_sigaction = forward
                        as extern "C" fn(libc::c_int, *mut libc::siginfo_t, *mut libc::c_void)
                        as usize;
                    action.sa_flags = libc::SA_SIGINFO | libc::SA_RESTART;
                    libc::sigemptyset(&mut action.sa_mask);
                    for blocked in FORWARDED {
                        libc::sigaddset(&mut action.sa_mask, blocked);
                    }
                    let mut replaced: libc::sigaction = std::mem::zeroed();
                    if libc::sigaction(signal, &action, &mut replaced) == 0 {
                        previous.push((signal, replaced));
                    }
                }
            }
            Forwarding {
                previous,
                #[cfg(test)]
                _serial: serial,
            }
        }

        /// From now on the signals go to `pid`; one that came before is sent now.
        pub(super) fn watch(&self, pid: u32) {
            let Ok(pid) = i32::try_from(pid) else {
                return;
            };
            CHILD.store(pid, SeqCst);
            let pending = PENDING.swap(0, SeqCst);
            if pending != 0 {
                // SAFETY: `kill` takes plain integers; `pid` is the unreaped child.
                unsafe {
                    libc::kill(pid, pending);
                }
            }
        }

        /// Blocks until `child` has ended, without reaping it (`waitid` with `WNOWAIT`), so its
        /// pid stays taken while [`CHILD`] still names it; then clears [`CHILD`]. The caller
        /// reaps. Where `waitid` fails for another reason than an interruption, the child is
        /// waited for by [`Child::wait`] after [`CHILD`] is cleared, which reaps it.
        pub(super) fn wait(&self, child: &mut Child) -> io::Result<Received> {
            let pid = child.id();
            let unreaped = loop {
                // SAFETY: `info` is plain C data that `waitid` fills.
                let result = unsafe {
                    let mut info: libc::siginfo_t = std::mem::zeroed();
                    libc::waitid(
                        libc::P_PID,
                        pid as libc::id_t,
                        &mut info,
                        libc::WEXITED | libc::WNOWAIT,
                    )
                };
                if result == 0 {
                    break true;
                }
                if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                    break false;
                }
            };
            if !unreaped {
                let status = child.wait();
                CHILD.store(0, SeqCst);
                status?;
            }
            CHILD.store(0, SeqCst);
            Ok(Received {
                mask: MASK.load(SeqCst),
                last: LAST.load(SeqCst),
            })
        }
    }

    impl Drop for Forwarding {
        /// Puts the dispositions back, unless a signal reached the runner during the run: the
        /// handlers then stay. A `killpg` from a process reaches the runner twice, once with the
        /// group and once sent on by the box that ran it, and the second copy can land after the
        /// child ended. With the default disposition back it would kill the runner with
        /// `128 + signal` in place of the child's own exit code. With [`CHILD`] cleared the handler
        /// only records.
        fn drop(&mut self) {
            CHILD.store(0, SeqCst);
            if MASK.load(SeqCst) != 0 {
                return;
            }
            for (signal, action) in &self.previous {
                // SAFETY: `action` is the disposition `sigaction` returned for `signal`.
                unsafe {
                    libc::sigaction(*signal, action, std::ptr::null_mut());
                }
            }
        }
    }

    // W2-2 (re-review 2 m-1): a kernel-sent signal that comes before the child is registered is
    // kept and sent once it is (the child may have been forked after the group was signalled);
    // one that comes after is recorded and not sent (the child got it with the group).
    // mutation: drop the pending store for a kernel-sent signal; send a kernel-sent signal on.
    #[cfg(all(test, target_os = "linux"))]
    mod tests {
        use super::*;
        use std::os::unix::process::ExitStatusExt;

        fn from_kernel() -> libc::siginfo_t {
            // SAFETY: `siginfo_t` is plain C data; all zeroes is a valid value.
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            info.si_code = libc::SI_KERNEL;
            info
        }

        fn disposition(signal: libc::c_int) -> libc::sighandler_t {
            // SAFETY: `sigaction` is plain C data; a null new action only reads the current one.
            unsafe {
                let mut current: libc::sigaction = std::mem::zeroed();
                assert_eq!(libc::sigaction(signal, std::ptr::null(), &mut current), 0);
                current.sa_sigaction
            }
        }

        /// Serializes access to process-wide signal dispositions and restores every [`FORWARDED`]
        /// signal to its saved `sigaction` on drop (including on panic).
        struct SignalScope {
            saved: [(libc::c_int, libc::sigaction); FORWARDED.len()],
            /// Dropped after [`Drop::drop`], so [`SERIAL`] stays held until dispositions are back.
            _serial: SerialGuard,
        }

        impl SignalScope {
            fn enter() -> Self {
                let serial = SerialGuard::acquire();
                let saved = FORWARDED.map(|signal| {
                    // SAFETY: `sigaction` is plain C data; a null new action only reads the current one.
                    let current = unsafe {
                        let mut current: libc::sigaction = std::mem::zeroed();
                        assert_eq!(libc::sigaction(signal, std::ptr::null(), &mut current), 0);
                        current
                    };
                    (signal, current)
                });
                Self {
                    saved,
                    _serial: serial,
                }
            }

            fn set_disposition(&self, signal: libc::c_int, handler: libc::sighandler_t) {
                // SAFETY: `action` is plain C data zeroed then filled with a valid disposition
                // (`SIG_DFL` or `SIG_IGN`) and an empty signal mask.
                unsafe {
                    let mut action: libc::sigaction = std::mem::zeroed();
                    action.sa_sigaction = handler;
                    libc::sigemptyset(&mut action.sa_mask);
                    assert_eq!(libc::sigaction(signal, &action, std::ptr::null_mut()), 0);
                }
            }
        }

        impl Drop for SignalScope {
            fn drop(&mut self) {
                for (signal, action) in &self.saved {
                    // SAFETY: `action` is the disposition `sigaction` returned for `signal`.
                    unsafe {
                        libc::sigaction(*signal, action, std::ptr::null_mut());
                    }
                }
            }
        }

        fn spawn_sleep(secs: &str) -> std::process::Child {
            use std::os::unix::process::CommandExt;
            let mut cmd = std::process::Command::new("sleep");
            cmd.arg(secs);
            // Reset forwarded signals to defaults in the child so `SIGTERM` kills `sleep` even
            // when the test runner inherited `SIGTERM` ignored.
            // SAFETY: `signal` is async-signal-safe and changes only the child's dispositions.
            unsafe {
                cmd.pre_exec(|| {
                    for sig in FORWARDED {
                        libc::signal(sig, libc::SIG_DFL);
                    }
                    Ok(())
                });
            }
            cmd.spawn().unwrap()
        }

        // A run that no signal reached puts the previous disposition back; one that a signal reached keeps
        // the handler, so a late copy of that signal is recorded and does not kill the runner.
        // mutation: always put the dispositions back; never put them back.
        #[test]
        fn the_handler_stays_after_a_run_that_a_signal_reached_and_goes_after_one_that_none_reached(
        ) {
            let scope = SignalScope::enter();
            // A backgrounded test runner starts with SIGINT ignored, which `Forwarding::install`
            // intentionally leaves alone; install `SIG_DFL` for this test and let `scope` restore
            // the original disposition on drop.
            scope.set_disposition(libc::SIGINT, libc::SIG_DFL);
            let handler = forward
                as extern "C" fn(libc::c_int, *mut libc::siginfo_t, *mut libc::c_void)
                as libc::sighandler_t;

            let quiet = Forwarding::install();
            assert_eq!(disposition(libc::SIGINT), handler, "installed (quiet run)");
            drop(quiet);
            assert_eq!(
                disposition(libc::SIGINT),
                libc::SIG_DFL,
                "no signal came: put back"
            );

            let mut info = from_kernel();
            let reached = Forwarding::install();
            assert_eq!(disposition(libc::SIGINT), handler, "installed");
            forward(libc::SIGINT, &mut info, std::ptr::null_mut());
            drop(reached);
            assert_eq!(
                disposition(libc::SIGINT),
                handler,
                "a signal came: the handler stays"
            );
        }

        // A signal the process was started ignoring (a background job's SIGINT, `nohup`'s SIGHUP)
        // stays ignored across `Forwarding::install` and drop.
        // mutation: install `forward` even when the current disposition is `SIG_IGN`.
        #[test]
        fn an_ignored_signal_stays_ignored_across_install_and_drop() {
            let scope = SignalScope::enter();
            scope.set_disposition(libc::SIGINT, libc::SIG_IGN);

            let forwarding = Forwarding::install();
            assert_eq!(
                disposition(libc::SIGINT),
                libc::SIG_IGN,
                "install must leave an ignored signal ignored"
            );
            drop(forwarding);
            assert_eq!(
                disposition(libc::SIGINT),
                libc::SIG_IGN,
                "drop must leave an ignored signal ignored"
            );
        }

        #[test]
        fn a_kernel_signal_before_the_child_is_sent_on_and_one_after_is_not() {
            let _scope = SignalScope::enter();
            let mut info = from_kernel();

            let early = Forwarding::install();
            forward(libc::SIGTERM, &mut info, std::ptr::null_mut());
            assert_eq!(PENDING.load(SeqCst), libc::SIGTERM, "kept pending");
            let mut child = spawn_sleep("5");
            early.watch(child.id());
            let received = early.wait(&mut child).unwrap();
            drop(early);
            assert_eq!(child.wait().unwrap().signal(), Some(libc::SIGTERM));
            assert!(received.contains(libc::SIGTERM));

            let late = Forwarding::install();
            let mut child = spawn_sleep("1");
            late.watch(child.id());
            forward(libc::SIGTERM, &mut info, std::ptr::null_mut());
            assert_eq!(PENDING.load(SeqCst), 0);
            let received = late.wait(&mut child).unwrap();
            drop(late);
            assert_eq!(
                child.wait().unwrap().code(),
                Some(0),
                "a kernel signal after the child was registered was sent on"
            );
            assert!(received.contains(libc::SIGTERM));
        }

        // The child is the signals' target the moment `Watch::spawn` returns: a terminal's Ctrl-C
        // that comes then reached it with its group, so it is recorded and not kept pending to be
        // sent a second time. A caller that did work between the spawn and the registration (a
        // thread to start) let the script see two SIGINTs when the runner was slow (bug
        // 2026-11-23-a-terminal-ctrl-c-reaches-the-script-once-...).
        // mutation: have `Watch::spawn` leave the registration to the caller.
        #[test]
        fn a_kernel_signal_right_after_watch_spawn_is_not_kept_for_a_second_send() {
            let _scope = SignalScope::enter();
            let mut info = from_kernel();
            let watch = super::super::Watch::start();
            let mut child = watch.spawn(|| Ok(spawn_sleep("1"))).unwrap();
            assert_eq!(CHILD.load(SeqCst), child.id() as i32, "registered");
            forward(libc::SIGTERM, &mut info, std::ptr::null_mut());
            assert_eq!(PENDING.load(SeqCst), 0, "not kept pending");
            let (status, received) = watch.wait(&mut child).unwrap();
            assert_eq!(
                status.code(),
                Some(0),
                "the child was not sent a second one"
            );
            assert!(received.contains(libc::SIGTERM));
        }
    }
}

// The tests start processes and read how a signal ended them: unix only.
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn received(signals: &[i32]) -> Received {
        let mut r = Received::default();
        for s in signals {
            r.mask |= 1 << *s;
            r.last = *s;
        }
        r
    }

    fn status(shell: &str) -> ExitStatus {
        use std::os::unix::process::CommandExt;
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", shell]);
        // A test runner started in the background (or under `nohup`) can inherit SIGINT, SIGTERM
        // or SIGHUP ignored, which `sh` preserves so `kill -INT $$` would exit 0 instead of
        // terminating by signal. Reset them to defaults in the child only.
        // SAFETY: `signal` is async-signal-safe and changes only the child's dispositions.
        unsafe {
            cmd.pre_exec(|| {
                for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
                    libc::signal(sig, libc::SIG_DFL);
                }
                Ok(())
            });
        }
        cmd.status().unwrap()
    }

    // A script ended by a signal the runner forwarded stops the run; a script that handled it and
    // exited, or one that a signal the runner never got ended, passes its own code through.
    // mutation: stop the run whenever a signal came; ignore which signal ended the script.
    #[test]
    fn a_script_stops_the_run_only_when_a_forwarded_signal_ended_it() {
        let killed = status("kill -TERM $$");
        assert_eq!(terminating_signal(killed), Some(libc::SIGTERM));
        let exited = status("exit 3");
        assert_eq!(
            script_stopped(killed, received(&[15])),
            Some(StoppedBySignal(15))
        );
        assert_eq!(script_stopped(exited, received(&[15])), None);
        assert_eq!(script_stopped(killed, received(&[])), None);
        assert_eq!(script_stopped(killed, received(&[2])), None);
    }

    // A setup step stops the setup whenever a signal came, so no further step runs and no stamp
    // is written.
    // mutation: stop only a step a signal ended; go on after a step that exited 0.
    #[test]
    fn a_setup_step_stops_the_setup_whenever_a_signal_came() {
        let killed = status("kill -INT $$");
        assert_eq!(terminating_signal(killed), Some(libc::SIGINT));
        let exited = status("exit 0");
        assert_eq!(
            step_stopped(killed, received(&[15, 2])),
            Some(StoppedBySignal(2))
        );
        assert_eq!(
            step_stopped(killed, received(&[2, 15])),
            Some(StoppedBySignal(2))
        );
        assert_eq!(
            step_stopped(exited, received(&[1])),
            Some(StoppedBySignal(1))
        );
        assert_eq!(step_stopped(exited, received(&[])), None);
        assert_eq!(step_stopped(killed, received(&[])), None);
    }
}
