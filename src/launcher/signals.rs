//! The signals that the launcher acts on, as bytes on a pipe that its `poll` loop reads.

use std::io::Error;
use std::os::fd::{AsRawFd, IntoRawFd, OwnedFd};
use std::sync::atomic::{AtomicI32, Ordering};

use super::pump::non_blocking;

/// The end of the pipe that the handler writes to. It stays open for the life of the process.
static WAKE: AtomicI32 = AtomicI32::new(-1);

/// Catches `SIGTERM`, `SIGHUP`, `SIGINT` (stop) and `SIGUSR1` (take the release now) from here on,
/// and gives the end of the pipe where they arrive. A child inherits neither the pipe nor the
/// handlers.
pub(super) fn catch() -> std::io::Result<OwnedFd> {
    let from = open_pipe()?;
    for signal in [libc::SIGTERM, libc::SIGHUP, libc::SIGINT, libc::SIGUSR1] {
        // SAFETY: `action` is plain C data, zeroed and then filled; `note` does only what a
        // signal handler may do.
        let caught = unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = note as extern "C" fn(libc::c_int) as libc::sighandler_t;
            action.sa_flags = libc::SA_RESTART;
            libc::sigemptyset(&mut action.sa_mask);
            libc::sigaction(signal, &action, std::ptr::null_mut())
        };
        if caught != 0 {
            return Err(Error::last_os_error());
        }
    }
    Ok(from)
}

/// Both ends close on exec, and a write never blocks: a full pipe already holds enough bytes.
fn open_pipe() -> std::io::Result<OwnedFd> {
    let (from, to) = std::io::pipe()?;
    non_blocking(to.as_raw_fd())?;
    WAKE.store(OwnedFd::from(to).into_raw_fd(), Ordering::SeqCst);
    Ok(from.into())
}

/// The handler: one byte for one signal, its number, and `errno` as it was.
extern "C" fn note(signal: libc::c_int) {
    let byte = signal as u8;
    // SAFETY: `write` and the place of `errno` may be used in a signal handler, and `byte` is one
    // readable byte.
    unsafe {
        let errno = errno();
        let before = *errno;
        libc::write(WAKE.load(Ordering::SeqCst), (&raw const byte).cast(), 1);
        *errno = before;
    }
}

/// Where this thread keeps `errno`.
fn errno() -> *mut libc::c_int {
    #[cfg(target_os = "linux")]
    use libc::__errno_location as place;
    #[cfg(not(target_os = "linux"))]
    use libc::__error as place;
    // SAFETY: the call takes nothing and gives a pointer that is valid for the calling thread.
    unsafe { place() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::{Read, Write};
    use std::mem::ManuallyDrop;
    use std::os::fd::FromRawFd;

    /// Calls the handler as a function: caught signals would change the whole test process.
    #[test]
    fn each_signal_is_one_byte_and_a_full_pipe_neither_blocks_nor_changes_errno() {
        let mut from = File::from(open_pipe().unwrap());
        let wake = WAKE.load(Ordering::SeqCst);
        for fd in [from.as_raw_fd(), wake] {
            // SAFETY: `fcntl` with `F_GETFD` takes no pointer.
            let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
            assert_eq!(flags & libc::FD_CLOEXEC, libc::FD_CLOEXEC);
        }

        let signals = [libc::SIGUSR1, libc::SIGTERM, libc::SIGHUP, libc::SIGINT];
        for signal in signals {
            note(signal);
        }
        let mut bytes = [0; 8];
        assert_eq!(from.read(&mut bytes).unwrap(), 4);
        assert_eq!(bytes[..4], signals.map(|signal| signal as u8));

        // SAFETY: `wake` is open, and `ManuallyDrop` leaves it so.
        let mut to = ManuallyDrop::new(unsafe { File::from_raw_fd(wake) });
        while to.write(&[b'x'; 1 << 12]).is_ok() {}
        while to.write(b"x").is_ok() {}
        // SAFETY: the pointer is valid for this thread.
        unsafe { *errno() = libc::ENOENT };
        note(libc::SIGTERM);
        assert_eq!(Error::last_os_error().raw_os_error(), Some(libc::ENOENT));
    }
}
