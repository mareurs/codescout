//! What the runner does with SIGINT, SIGTERM and SIGHUP while it waits for a child: the script, or
//! an installer step of a setup.
//!
//! A terminal's Ctrl-C reaches the whole foreground process group, the child included, and
//! `run_command` kills the process group. A signal sent to the runner alone (a `kill <pid>`, a
//! supervisor's SIGTERM) would otherwise end the runner and leave the child running. So on unix,
//! while a child runs, the runner catches the three signals and sends each one that a process
//! sent it (`kill`) on to the child, the second and later ones too, then waits for the child to
//! end. A signal the kernel sent to the whole group (a terminal's Ctrl-C, a hangup's SIGHUP;
//! Linux tells it by `SI_KERNEL`) already reached the child and is not sent again. The child
//! stays in the runner's process group, so the terminal's Ctrl-C still reaches it directly, once.
//! A `killpg` from another process is a `kill`, so the child gets that one twice. Elsewhere than
//! Linux every caught signal is sent on, and a terminal's Ctrl-C reaches the child twice.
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

    /// The child that the signals go to from now on; a signal that came before it is sent now.
    pub(crate) fn child(&self, child: &Child) {
        #[cfg(unix)]
        self.inner.watch(child.id());
        #[cfg(not(unix))]
        let _ = child;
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
    use std::sync::atomic::{AtomicI32, AtomicU64, Ordering::SeqCst};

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

    /// The handler: records the signal and sends it on to the child, or leaves it pending when
    /// there is no child yet. Async-signal-safe: atomics, a read of `info` and `kill` only.
    ///
    /// A signal the kernel sent ([`from_the_kernel`]: a terminal's Ctrl-C, or the SIGHUP of a
    /// hangup) went to the terminal's whole foreground process group, the child included, so it
    /// is recorded and not sent again: the child gets it once, as it did without the runner.
    /// When there is no child yet, it may have been signalled before the child was forked, so it
    /// is kept pending, and [`Forwarding::watch`] sends it.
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
        if from_the_kernel(info) {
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
    }

    impl Forwarding {
        /// Installs [`forward`] for each of [`FORWARDED`] that is not ignored. `SA_SIGINFO`, so
        /// the handler sees who sent the signal; `SA_RESTART`, so a read or a wait that the
        /// signal interrupts goes on. All three are blocked while the handler runs, so one
        /// handler never interrupts another between its store of [`PENDING`] and its read of
        /// [`CHILD`], where the outer signal would be lost.
        pub(super) fn install() -> Self {
            CHILD.store(0, SeqCst);
            PENDING.store(0, SeqCst);
            MASK.store(0, SeqCst);
            LAST.store(0, SeqCst);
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
            Forwarding { previous }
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
        fn drop(&mut self) {
            CHILD.store(0, SeqCst);
            for (signal, action) in &self.previous {
                // SAFETY: `action` is the disposition `sigaction` returned for `signal`.
                unsafe {
                    libc::sigaction(*signal, action, std::ptr::null_mut());
                }
            }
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
        std::process::Command::new("sh")
            .args(["-c", shell])
            .status()
            .unwrap()
    }

    // A script ended by a signal the runner forwarded stops the run; a script that handled it and
    // exited, or one that a signal the runner never got ended, passes its own code through.
    // mutation: stop the run whenever a signal came; ignore which signal ended the script.
    #[test]
    fn a_script_stops_the_run_only_when_a_forwarded_signal_ended_it() {
        let killed = status("kill -TERM $$");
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
        let exited = status("exit 0");
        assert_eq!(
            step_stopped(killed, received(&[15, 2])),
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
