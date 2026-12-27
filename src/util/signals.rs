//! Process shutdown signals backed by a POSIX self-pipe on unix.
//!
//! `tokio::signal::unix` wakes its signal driver by writing a byte to a `UnixStream::pair()`,
//! whose `Write` impl calls `libc::send(..., MSG_NOSIGNAL)` (the `sendto` syscall on Linux).
//! Seccomp network filters that deny `sendto` with `EPERM` — including `codex sandbox`
//! (`workspace-write`) — silently break `tokio::signal`: `sigaction` still replaces `SIG_DFL`,
//! then every signal handler write fails with `EPERM` and is discarded, leaving the process
//! immune to `SIGTERM`, `SIGINT` and `SIGHUP` while stdin stays open or a mux serves its socket.
//!
//! Using an ordinary POSIX pipe (`pipe2(2)` / `pipe(2)` + `write(2)` + `read(2)`) needs no socket
//! syscalls.

#[cfg(unix)]
mod unix_signals {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
    use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
    use std::sync::OnceLock;

    pub(super) const BIT_TERM: u32 = 1 << 0;
    pub(super) const BIT_HUP: u32 = 1 << 1;
    pub(super) const BIT_INT: u32 = 1 << 2;
    pub(super) const MASK_ALL: u32 = BIT_TERM | BIT_HUP | BIT_INT;
    pub(super) const MASK_TERM_INT: u32 = BIT_TERM | BIT_INT;

    /// Bitmask of shutdown signals delivered since the last [`recv`].
    static PENDING: AtomicU32 = AtomicU32::new(0);
    /// Write end of the immortal self-pipe (`-1` until initialized). Never closed, so the
    /// async-signal-safe handler below can never write to a closed or reused descriptor.
    static WAKE_WRITE_FD: AtomicI32 = AtomicI32::new(-1);

    struct SelfPipe {
        read: OwnedFd,
        _write: OwnedFd,
    }

    static SELF_PIPE: OnceLock<SelfPipe> = OnceLock::new();

    #[cfg(not(any(
        target_os = "linux",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd"
    )))]
    fn set_cloexec_and_nonblock(fd: RawFd) -> std::io::Result<()> {
        // SAFETY: `fd` is a live descriptor owned by the caller.
        let fd_flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
        if fd_flags < 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: `fd` is a valid descriptor and `FD_CLOEXEC` is a valid `F_SETFD` flag.
        if unsafe { libc::fcntl(fd, libc::F_SETFD, fd_flags | libc::FD_CLOEXEC) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: `fd` is a live descriptor owned by the caller.
        let fl_flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        if fl_flags < 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: `fd` is a valid descriptor and `O_NONBLOCK` is a valid `F_SETFL` flag.
        if unsafe { libc::fcntl(fd, libc::F_SETFL, fl_flags | libc::O_NONBLOCK) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }

    #[cfg(any(
        target_os = "linux",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd"
    ))]
    pub(super) fn create_nonblocking_pipe() -> std::io::Result<(OwnedFd, OwnedFd)> {
        let mut fds = [0 as RawFd; 2];
        // SAFETY: `fds` is a valid two-element buffer for `pipe2(2)`.
        if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: `pipe2(2)` succeeded and returned two newly owned descriptors.
        let read = unsafe { OwnedFd::from_raw_fd(fds[0]) };
        // SAFETY: `pipe2(2)` succeeded and returned two newly owned descriptors.
        let write = unsafe { OwnedFd::from_raw_fd(fds[1]) };
        Ok((read, write))
    }

    #[cfg(not(any(
        target_os = "linux",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd"
    )))]
    pub(super) fn create_nonblocking_pipe() -> std::io::Result<(OwnedFd, OwnedFd)> {
        let mut fds = [0 as RawFd; 2];
        // SAFETY: `fds` is a valid two-element buffer for `pipe(2)`.
        if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: `pipe(2)` succeeded and returned two newly owned descriptors.
        let read = unsafe { OwnedFd::from_raw_fd(fds[0]) };
        // SAFETY: `pipe(2)` succeeded and returned two newly owned descriptors.
        let write = unsafe { OwnedFd::from_raw_fd(fds[1]) };
        set_cloexec_and_nonblock(read.as_raw_fd())?;
        set_cloexec_and_nonblock(write.as_raw_fd())?;
        Ok((read, write))
    }

    fn ensure_self_pipe() -> std::io::Result<RawFd> {
        if let Some(pipe) = SELF_PIPE.get() {
            return Ok(pipe.read.as_raw_fd());
        }
        let (read, write) = create_nonblocking_pipe()?;
        let pipe = SELF_PIPE.get_or_init(|| {
            // Stored inside `get_or_init` so any thread observing `SELF_PIPE.get() == Some(_)` is
            // synchronized-after this write and sees the winning pipe's write fd.
            WAKE_WRITE_FD.store(write.as_raw_fd(), Ordering::Release);
            SelfPipe {
                read,
                _write: write,
            }
        });
        Ok(pipe.read.as_raw_fd())
    }

    /// Save and restore thread-local `errno` around async-signal-safe syscalls inside the signal
    /// handler so a `write(2)` returning `EAGAIN` never clobbers an interrupted syscall's `errno`.
    struct ErrnoGuard {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "freebsd"))]
        saved: libc::c_int,
    }

    impl ErrnoGuard {
        fn save() -> Self {
            #[cfg(target_os = "linux")]
            // SAFETY: `__errno_location` returns a valid pointer to this thread's `errno`.
            let saved = unsafe { *libc::__errno_location() };
            #[cfg(any(target_os = "macos", target_os = "freebsd"))]
            // SAFETY: `__error` returns a valid pointer to this thread's `errno`.
            let saved = unsafe { *libc::__error() };
            Self {
                #[cfg(any(target_os = "linux", target_os = "macos", target_os = "freebsd"))]
                saved,
            }
        }
    }

    impl Drop for ErrnoGuard {
        fn drop(&mut self) {
            #[cfg(target_os = "linux")]
            // SAFETY: `__errno_location` returns a valid pointer to this thread's `errno`.
            unsafe {
                *libc::__errno_location() = self.saved;
            }
            #[cfg(any(target_os = "macos", target_os = "freebsd"))]
            // SAFETY: `__error` returns a valid pointer to this thread's `errno`.
            unsafe {
                *libc::__error() = self.saved;
            }
        }
    }

    /// Async-signal-safe handler: records the signal bit and wakes the self-pipe with `write(2)`.
    extern "C" fn handle_signal(sig: libc::c_int) {
        let _errno = ErrnoGuard::save();
        let bit = match sig {
            libc::SIGTERM => BIT_TERM,
            libc::SIGHUP => BIT_HUP,
            libc::SIGINT => BIT_INT,
            _ => return,
        };
        PENDING.fetch_or(bit, Ordering::Release);
        let fd = WAKE_WRITE_FD.load(Ordering::Acquire);
        if fd >= 0 {
            let byte: u8 = 1;
            // SAFETY: `libc::write` is async-signal-safe; `fd` is the immortal non-blocking
            // write end of `SELF_PIPE`, and `&byte` is valid for 1 byte.
            let _ = unsafe { libc::write(fd, (&byte as *const u8).cast::<libc::c_void>(), 1) };
        }
    }

    fn install_handler(sig: libc::c_int) -> std::io::Result<()> {
        // SAFETY: `libc::sigaction` is plain C data; `handle_signal` is an async-signal-safe
        // `extern "C"` handler installed with `SA_RESTART`.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = handle_signal as extern "C" fn(libc::c_int) as usize;
            action.sa_flags = libc::SA_RESTART;
            libc::sigemptyset(&mut action.sa_mask);
            if libc::sigaction(sig, &action, std::ptr::null_mut()) != 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
        Ok(())
    }

    pub(super) fn install_mask(
        watched_mask: u32,
    ) -> std::io::Result<tokio::io::unix::AsyncFd<OwnedFd>> {
        let read_fd = ensure_self_pipe()?;
        // Dup the read end so this `AsyncFd` owns an independent descriptor registered on the
        // current Tokio runtime's reactor; dropping `ShutdownSignals` deregisters and closes only
        // the dup while keeping `SELF_PIPE` alive.
        // SAFETY: `read_fd` is the live read end of `SELF_PIPE`.
        let dup_fd = unsafe { libc::fcntl(read_fd, libc::F_DUPFD_CLOEXEC, 0) };
        if dup_fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: `F_DUPFD_CLOEXEC` succeeded and returned a newly owned descriptor.
        let owned_dup = unsafe { OwnedFd::from_raw_fd(dup_fd) };
        // Register handlers AFTER the self-pipe and `WAKE_WRITE_FD` are ready so a signal
        // arriving immediately after `sigaction` always finds a valid `WAKE_WRITE_FD`.
        if watched_mask & BIT_TERM != 0 {
            install_handler(libc::SIGTERM)?;
        }
        if watched_mask & BIT_HUP != 0 {
            install_handler(libc::SIGHUP)?;
        }
        if watched_mask & BIT_INT != 0 {
            install_handler(libc::SIGINT)?;
        }
        tokio::io::unix::AsyncFd::with_interest(owned_dup, tokio::io::Interest::READABLE)
    }

    fn drain_pipe(fd: RawFd) {
        let mut buf = [0u8; 64];
        loop {
            // SAFETY: `fd` is a live non-blocking pipe read end and `buf` is valid for its length.
            let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast::<libc::c_void>(), buf.len()) };
            if n > 0 {
                continue;
            }
            if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
    }

    fn take_pending_from(pending: &AtomicU32, watched_mask: u32) -> Option<&'static str> {
        // Priority order matches the former `biased` `select!`: SIGTERM > SIGHUP > SIGINT.
        for (bit, name) in [
            (BIT_TERM, "SIGTERM"),
            (BIT_HUP, "SIGHUP"),
            (BIT_INT, "SIGINT"),
        ] {
            if watched_mask & bit != 0 && pending.fetch_and(!bit, Ordering::AcqRel) & bit != 0 {
                return Some(name);
            }
        }
        None
    }

    pub(super) async fn recv_from(
        wake_rx: &mut tokio::io::unix::AsyncFd<OwnedFd>,
        pending: &AtomicU32,
        watched_mask: u32,
    ) -> &'static str {
        loop {
            if let Some(name) = take_pending_from(pending, watched_mask) {
                drain_pipe(wake_rx.get_ref().as_raw_fd());
                return name;
            }
            let Ok(mut guard) = wake_rx.readable().await else {
                std::future::pending::<()>().await;
                unreachable!()
            };
            drain_pipe(wake_rx.get_ref().as_raw_fd());
            guard.clear_ready();
        }
    }

    pub(super) async fn recv(
        wake_rx: &mut tokio::io::unix::AsyncFd<OwnedFd>,
        watched_mask: u32,
    ) -> &'static str {
        recv_from(wake_rx, &PENDING, watched_mask).await
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn wake(wr: &OwnedFd) {
            let byte: u8 = 1;
            // SAFETY: `wr` is a live non-blocking pipe write end and `&byte` is valid for 1 byte.
            let n = unsafe {
                libc::write(
                    wr.as_raw_fd(),
                    (&byte as *const u8).cast::<libc::c_void>(),
                    1,
                )
            };
            assert_eq!(n, 1);
        }

        /// A `MASK_TERM_INT` consumer (used by the LSP mux) must ignore `BIT_HUP` without
        /// clearing it, and must still wake on `SIGTERM` and `SIGINT` in priority order.
        /// Uses a private pipe and atomic mask so parallel `--lib` tests cannot interfere.
        #[tokio::test]
        async fn term_and_int_mask_ignores_sighup_and_receives_sigterm_and_sigint() {
            let (rd, wr) = create_nonblocking_pipe().unwrap();
            let mut wake_rx =
                tokio::io::unix::AsyncFd::with_interest(rd, tokio::io::Interest::READABLE).unwrap();
            let pending = AtomicU32::new(0);

            // Simulate SIGHUP delivery: a TERM|INT watcher must stay asleep and leave BIT_HUP set.
            pending.fetch_or(BIT_HUP, Ordering::Release);
            wake(&wr);
            let hup_wait = tokio::time::timeout(
                std::time::Duration::from_millis(50),
                recv_from(&mut wake_rx, &pending, MASK_TERM_INT),
            )
            .await;
            assert!(
                hup_wait.is_err(),
                "MASK_TERM_INT receiver must not wake for SIGHUP"
            );
            assert_eq!(
                pending.load(Ordering::Acquire) & BIT_HUP,
                BIT_HUP,
                "unwatched BIT_HUP must remain unconsumed"
            );

            // Deliver both SIGINT and SIGTERM: SIGTERM wins first, then SIGINT, while BIT_HUP
            // remains untouched for a MASK_ALL receiver.
            pending.fetch_or(BIT_INT | BIT_TERM, Ordering::Release);
            wake(&wr);
            let first = tokio::time::timeout(
                std::time::Duration::from_millis(200),
                recv_from(&mut wake_rx, &pending, MASK_TERM_INT),
            )
            .await
            .expect("SIGTERM must wake immediately");
            assert_eq!(first, "SIGTERM");

            let second = tokio::time::timeout(
                std::time::Duration::from_millis(200),
                recv_from(&mut wake_rx, &pending, MASK_TERM_INT),
            )
            .await
            .expect("queued SIGINT must be delivered next");
            assert_eq!(second, "SIGINT");

            assert_eq!(
                pending.load(Ordering::Acquire),
                BIT_HUP,
                "only BIT_HUP should remain after TERM and INT are consumed"
            );

            // A MASK_ALL receiver consumes the remaining SIGHUP.
            let third = tokio::time::timeout(
                std::time::Duration::from_millis(200),
                recv_from(&mut wake_rx, &pending, MASK_ALL),
            )
            .await
            .expect("MASK_ALL receiver must consume remaining SIGHUP");
            assert_eq!(third, "SIGHUP");
            assert_eq!(pending.load(Ordering::Acquire), 0);
        }
    }
}

/// Create a non-blocking, close-on-exec POSIX pipe `(read, write)`.
#[cfg(unix)]
pub(crate) fn create_nonblocking_pipe(
) -> std::io::Result<(std::os::fd::OwnedFd, std::os::fd::OwnedFd)> {
    unix_signals::create_nonblocking_pipe()
}

/// The signals that ask this process to shut down, registered when the value is built.
///
/// On unix, registering a signal replaces its default action, which ends the process at once
/// and leaves nothing on record. A signal that arrives after `install` and before the first
/// `recv` is held, and that `recv` returns it. So a server or mux that installs these before it
/// announces readiness handles every shutdown signal a caller can send once it is reachable.
///
/// On unix this uses a POSIX self-pipe (`unix_signals`) rather than `tokio::signal::unix`, so
/// seccomp filters that block `sendto` on Unix sockets cannot silently swallow shutdown signals.
/// The underlying signal bitmask (`PENDING`) and self-pipe are process-global and intended for a
/// single active consumer per process (the stdio, HTTP, dashboard, or LSP mux process).
/// On other targets only Ctrl-C is watched, and it is registered by the first `recv`.
pub(crate) struct ShutdownSignals {
    #[cfg(unix)]
    wake_rx: tokio::io::unix::AsyncFd<std::os::fd::OwnedFd>,
    #[cfg(unix)]
    watched_mask: u32,
}

impl ShutdownSignals {
    /// Register SIGTERM, SIGHUP and SIGINT now (unix). Fails only when the self-pipe or a signal
    /// handler cannot be registered.
    pub(crate) fn install() -> std::io::Result<Self> {
        #[cfg(unix)]
        {
            Ok(Self {
                wake_rx: unix_signals::install_mask(unix_signals::MASK_ALL)?,
                watched_mask: unix_signals::MASK_ALL,
            })
        }

        #[cfg(not(unix))]
        {
            Ok(Self {})
        }
    }

    /// Register `SIGTERM` and `SIGINT` now (unix), preserving the process's existing `SIGHUP`
    /// disposition (matching the prior `tokio::signal::unix` setup, which registered only
    /// `SIGTERM` and `SIGINT`).
    ///
    /// Note: if [`Self::install`] ran earlier in the same process, its `SIGHUP` handler remains
    /// installed and `SIGHUP` stays unwatched by `MASK_TERM_INT`.
    #[cfg(unix)]
    pub(crate) fn install_term_and_int() -> std::io::Result<Self> {
        Ok(Self {
            wake_rx: unix_signals::install_mask(unix_signals::MASK_TERM_INT)?,
            watched_mask: unix_signals::MASK_TERM_INT,
        })
    }

    /// Wait for the next watched shutdown signal and return its name: `"SIGTERM"`, `"SIGHUP"`
    /// or `"SIGINT"`.
    pub(crate) async fn recv(&mut self) -> &'static str {
        #[cfg(unix)]
        {
            unix_signals::recv(&mut self.wake_rx, self.watched_mask).await
        }

        #[cfg(not(unix))]
        {
            tokio::signal::ctrl_c().await.ok();
            "SIGINT"
        }
    }
}
