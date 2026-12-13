//! A pass-through for the output of a child process that also keeps its end.
//!
//! `codescout py` and `codescout box` run a script and must leave the script's output exactly as it
//! is, and a failed run's row in `usage.db` wants the last lines of that output. A [`Tee`] reads one
//! of the child's streams, writes every byte to the runner's own stream unchanged, and keeps the
//! last [`TAIL_BYTES`] bytes. [`reason_of`] turns the kept ends into the one line of the row.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The most bytes of a stream a [`Tee`] keeps.
pub const TAIL_BYTES: usize = 4096;
/// How long a [`Tee`] thread may sit idle in `read`, twice in a row, before [`Tee::finish`] takes the
/// stream for one that stays open. A script that leaves a background process holding its stderr
/// keeps the stream open for as long as that process lives; the run must not wait for it.
const GRACE: Duration = Duration::from_millis(300);
/// How many bytes beyond those the child left in its pipe [`Tee::finish`] still waits for. A pipe
/// holds at most this much when the child ends (the kernel's largest pipe), so more arriving means a
/// process the child left behind still writes, and the run does not wait for it.
// cap-class: NOT_A_CAP — bounds how long the runner waits for a stream after the child ended; the bytes already read are all written, and no result is shortened
const OWED_MAX_BYTES: u64 = 4 * 1024 * 1024;
/// The longest reason [`reason_of`] returns, in characters.
// cap-class: NOT_A_CAP — bounds the one-line reason stored in a usage row; the script's own stdout and stderr reach the caller whole through the tee, so no result is shortened
const REASON_CAP: usize = 400;
/// How many of the last non-empty stderr lines make the reason.
const REASON_LINES: usize = 3;

/// Where a [`Tee`] writes what it reads.
#[derive(Clone, Copy, Debug)]
pub enum Sink {
    Stdout,
    Stderr,
    /// Nowhere: the bytes are only kept (tests, and a caller that does not want them shown).
    Null,
}

/// What the thread of a [`Tee`] is doing, for [`Tee::finish`]: waiting for the stream to give bytes
/// (nothing is owed to the sink then), or busy with bytes it has read (a sink that is slow to take
/// them still owes them).
#[derive(Default)]
struct Progress {
    in_read: AtomicBool,
    read_total: AtomicU64,
}

/// Copies one stream of a child to a [`Sink`] unchanged and keeps its last [`TAIL_BYTES`] bytes.
pub struct Tee {
    kept: Arc<Mutex<Vec<u8>>>,
    ended: Receiver<()>,
    progress: Arc<Progress>,
}

impl Tee {
    /// Starts the thread. It reads until the stream closes, so a child that writes a lot never
    /// blocks on a full pipe, whatever the sink does.
    pub fn start(reader: impl Read + Send + 'static, sink: Sink) -> Tee {
        match sink {
            Sink::Stdout => Tee::start_into(reader, std::io::stdout()),
            Sink::Stderr => Tee::start_into(reader, std::io::stderr()),
            Sink::Null => Tee::start_into(reader, std::io::sink()),
        }
    }

    /// [`Tee::start`] with any writer as the sink.
    fn start_into(reader: impl Read + Send + 'static, writer: impl Write + Send + 'static) -> Tee {
        let kept = Arc::new(Mutex::new(Vec::new()));
        let progress = Arc::new(Progress::default());
        let (done, ended) = channel();
        let shared = Arc::clone(&kept);
        let watched = Arc::clone(&progress);
        std::thread::spawn(move || {
            pump_into(reader, writer, &shared, &watched);
            let _ = done.send(());
        });
        Tee {
            kept,
            ended,
            progress,
        }
    }

    /// Returns what was kept, as lossy UTF-8, once the thread has written every byte it read.
    /// Call it after the child ended: the stream closes then, unless a process the child left
    /// behind still holds it.
    ///
    /// The wait is for the thread, not for a clock: a sink that is slow to take the bytes (a pipe
    /// nobody reads yet) still gets all of them, because the runner exits right after this and
    /// would cut the thread off. Only a stream that gives nothing is given up on: the thread has been
    /// idle in `read` for two [`GRACE`] periods, or more than [`OWED_MAX_BYTES`] arrived since the
    /// call began (a process still writing). The text returned then is what was read so far.
    pub fn finish(self) -> String {
        let entered = self.progress.read_total.load(Ordering::SeqCst);
        let mut idle = 0;
        while let Err(RecvTimeoutError::Timeout) = self.ended.recv_timeout(GRACE) {
            let arrived = self.progress.read_total.load(Ordering::SeqCst) - entered;
            idle = if self.progress.in_read.load(Ordering::SeqCst) {
                idle + 1
            } else {
                0
            };
            if idle >= 2 || arrived > OWED_MAX_BYTES {
                break;
            }
        }
        let kept = self.kept.lock().map(|k| k.clone()).unwrap_or_default();
        let start = kept.len().saturating_sub(TAIL_BYTES);
        String::from_utf8_lossy(&kept[start..]).into_owned()
    }
}

/// [`pump_into`] that returns what it kept.
#[cfg(test)]
fn pump(reader: impl Read, writer: impl Write) -> Vec<u8> {
    let kept = Mutex::new(Vec::new());
    pump_into(reader, writer, &kept, &Progress::default());
    let mut kept = kept.into_inner().unwrap();
    let start = kept.len().saturating_sub(TAIL_BYTES);
    kept.drain(..start);
    kept
}

/// Reads `reader` to its end, writes every chunk to `writer` and keeps the last bytes in `kept`
/// (at most `2 * TAIL_BYTES` at any time; a caller takes the last [`TAIL_BYTES`]). A write error
/// stops the writing and nothing else: the reading goes on, so the child is never held up by a sink
/// that failed (the runner's own stream may be gone). `progress` says when the thread waits in
/// `read` and how much it has read.
fn pump_into(
    mut reader: impl Read,
    mut writer: impl Write,
    kept: &Mutex<Vec<u8>>,
    progress: &Progress,
) {
    let mut buffer = [0u8; 8192];
    let mut writing = true;
    loop {
        progress.in_read.store(true, Ordering::SeqCst);
        let read = reader.read(&mut buffer);
        progress.in_read.store(false, Ordering::SeqCst);
        let n = match read {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        progress.read_total.fetch_add(n as u64, Ordering::SeqCst);
        if writing && (writer.write_all(&buffer[..n]).is_err() || writer.flush().is_err()) {
            writing = false;
        }
        if let Ok(mut kept) = kept.lock() {
            kept.extend_from_slice(&buffer[..n]);
            // Trim in steps, so a flood costs one copy per `TAIL_BYTES` and not one per chunk.
            if kept.len() > 2 * TAIL_BYTES {
                let excess = kept.len() - TAIL_BYTES;
                kept.drain(..excess);
            }
        }
    }
}

/// Whether this process's stdout and stderr are one open file: `cmd 2>&1` into a pipe or a file, or
/// both on one terminal. A child that gets one pipe for both streams, copied to this stdout by one
/// [`Tee`], then reaches the caller's single reader in the order it wrote; with one pipe per stream
/// the two copy threads race, and the lines of one stream pass those of the other. Unix only: where
/// the answer is unknown it is `false`, which keeps one pipe per stream.
#[cfg(unix)]
pub fn stdout_and_stderr_are_one_file() -> bool {
    use std::os::fd::{AsFd, BorrowedFd};
    use std::os::unix::fs::MetadataExt;
    let identity = |fd: BorrowedFd<'_>| {
        let file = std::fs::File::from(fd.try_clone_to_owned().ok()?);
        let meta = file.metadata().ok()?;
        Some((meta.dev(), meta.ino()))
    };
    match (
        identity(std::io::stdout().as_fd()),
        identity(std::io::stderr().as_fd()),
    ) {
        (Some(out), Some(err)) => out == err,
        _ => false,
    }
}

/// See the unix version: where the two streams cannot be compared, they are not one file.
#[cfg(not(unix))]
pub fn stdout_and_stderr_are_one_file() -> bool {
    false
}

/// The one line a failed run's row keeps: the last line of `stdout_tail` that starts with
/// `NOT DONE` when there is one (the verbs of a box refuse that way), else the last three
/// non-empty lines of `stderr_tail` joined by ` | `, else nothing. One line, at most 400 characters.
/// `_code` is for the call sites; the reason does not depend on it.
pub fn reason_of(_code: i32, stdout_tail: &str, stderr_tail: &str) -> String {
    let refusal = stdout_tail
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with("NOT DONE"));
    let text = match refusal {
        Some(line) => line.to_string(),
        None => {
            let lines: Vec<&str> = stderr_tail
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            lines[lines.len().saturating_sub(REASON_LINES)..].join(" | ")
        }
    };
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(REASON_CAP)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{self, Cursor, Write};

    #[test]
    fn reason_of_prefers_the_not_done_line_of_stdout() {
        let stdout = "partial\nNOT DONE — a live entry has this title\nlater text\n";
        let stderr = "Traceback\nValueError: other\n";
        assert_eq!(
            reason_of(2, stdout, stderr),
            "NOT DONE — a live entry has this title"
        );
    }

    #[test]
    fn reason_of_takes_the_last_three_lines_of_stderr() {
        let stderr = "one\n\n  two  \nthree\nfour\n\n";
        assert_eq!(reason_of(1, "", stderr), "two | three | four");
        assert_eq!(reason_of(1, "no refusal here\n", "only\n"), "only");
    }

    #[test]
    fn reason_of_cuts_to_400_characters_on_one_line() {
        let long = format!("{}\n{}\n", "a".repeat(300), "b".repeat(300));
        let reason = reason_of(1, "", &long);
        assert_eq!(reason.chars().count(), 400);
        assert!(!reason.contains('\n'));
        assert!(reason.starts_with(&"a".repeat(300)));
    }

    #[test]
    fn reason_of_is_empty_for_no_output() {
        assert_eq!(reason_of(1, "", ""), "");
        assert_eq!(reason_of(1, "\n  \n", "\n\n"), "");
    }

    // mutation: write only the kept tail to the sink, or stop copying once the tail is full.
    #[test]
    fn the_tee_passes_bytes_through_and_keeps_only_the_tail() {
        let input: Vec<u8> = (0..100_000u32).map(|n| (n % 251) as u8).collect();
        let mut sink = Vec::new();
        let tail = pump(Cursor::new(input.clone()), &mut sink);
        assert_eq!(sink, input, "every byte reaches the sink, in order");
        assert_eq!(tail, input[input.len() - TAIL_BYTES..]);
    }

    struct Broken;
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    // mutation: return from the loop at the first write error, so the child's pipe fills and blocks it.
    #[test]
    fn a_sink_that_fails_does_not_stop_the_drain() {
        let input = vec![b'z'; 20_000];
        let tail = pump(Cursor::new(input), &mut Broken);
        assert_eq!(tail.len(), TAIL_BYTES, "the whole input was read");
    }

    /// A writer whose every write takes a while and that shares what it was given.
    struct Slow(Arc<Mutex<Vec<u8>>>);
    impl Write for Slow {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            std::thread::sleep(Duration::from_millis(400));
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    // mutation: make `finish` stop at the grace period whatever the thread is doing, so the output a
    // slow reader has not taken yet is lost when the runner exits.
    #[test]
    fn finish_waits_for_a_slow_sink_to_take_the_bytes_the_child_wrote() {
        // Three chunks of the reader's size, and a sink that takes 400 ms for each: well past the
        // 300 ms grace, with the stream already at its end.
        let input: Vec<u8> = (0..3 * 8192u32).map(|n| (n % 251) as u8).collect();
        let taken = Arc::new(Mutex::new(Vec::new()));
        let tee = Tee::start_into(Cursor::new(input.clone()), Slow(Arc::clone(&taken)));
        tee.finish();
        assert_eq!(
            *taken.lock().unwrap(),
            input,
            "every byte the child wrote reached the sink before `finish` returned"
        );
    }

    /// A stream that always has more: a process the child left behind that writes in a loop.
    struct Endless;
    impl Read for Endless {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            buf.fill(b'x');
            Ok(buf.len())
        }
    }

    // mutation: drop the OWED_MAX_BYTES test from `finish`, so a stream that never stops giving bytes
    // holds the runner for as long as the process that writes it lives. The sink takes 5 ms a write,
    // so the thread is busy writing when `finish` looks and the idle rule cannot end the wait: with an
    // instant sink the mutation survives (checked), because the thread is often in `read`.
    #[test]
    fn finish_gives_up_on_a_stream_a_process_keeps_writing() {
        struct Throttled;
        impl Write for Throttled {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                std::thread::sleep(Duration::from_millis(5));
                Ok(buf.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let (sent, got) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let tee = Tee::start_into(Endless, Throttled);
            let _ = sent.send(tee.finish());
        });
        let tail = got
            .recv_timeout(Duration::from_secs(20))
            .expect("finish never returned for a stream that never ends");
        assert_eq!(tail.len(), TAIL_BYTES, "the tail it had read so far");
    }

    #[test]
    fn finish_returns_the_tail_as_lossy_text() {
        let tee = Tee::start(Cursor::new(b"ok \xff\xfe end".to_vec()), Sink::Null);
        assert_eq!(tee.finish(), "ok \u{fffd}\u{fffd} end");
    }

    // mutation: join the thread in `finish`, so a stream a leftover process holds open blocks the run.
    #[cfg(unix)]
    #[test]
    fn finish_does_not_wait_for_a_stream_that_stays_open() {
        use std::os::unix::net::UnixStream;
        let (mut writer, reader) = UnixStream::pair().unwrap();
        writer.write_all(b"partial").unwrap();
        let (sent, got) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let tee = Tee::start(reader, Sink::Null);
            let _ = sent.send(tee.finish());
        });
        // `finish` runs on its own thread, so a wait for ever fails here instead of hanging the run.
        // The bound is loose on purpose: a normal run takes under 1 s, and a loaded machine must not
        // fail it. It tells "returns" from "never returns", not "is fast".
        let tail = got
            .recv_timeout(Duration::from_secs(30))
            .expect("finish waited for the open stream");
        assert_eq!(tail, "partial");
        drop(writer);
    }
}
