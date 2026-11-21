//! A pass-through for the output of a child process that also keeps its end.
//!
//! `codescout py` and `codescout box` run a script and must leave the script's output exactly as it
//! is, and a failed run's row in `usage.db` wants the last lines of that output. A [`Tee`] reads one
//! of the child's streams, writes every byte to the runner's own stream unchanged, and keeps the
//! last [`TAIL_BYTES`] bytes. [`reason_of`] turns the kept ends into the one line of the row.

use std::io::{Read, Write};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The most bytes of a stream a [`Tee`] keeps.
pub const TAIL_BYTES: usize = 4096;
/// How long [`Tee::finish`] waits for a stream to close once the child has ended. A script that
/// leaves a background process holding its stderr keeps the stream open for as long as that process
/// lives; the run must not wait for it.
const GRACE: Duration = Duration::from_millis(300);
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

/// Copies one stream of a child to a [`Sink`] unchanged and keeps its last [`TAIL_BYTES`] bytes.
pub struct Tee {
    kept: Arc<Mutex<Vec<u8>>>,
    ended: Receiver<()>,
}

impl Tee {
    /// Starts the thread. It reads until the stream closes, so a child that writes a lot never
    /// blocks on a full pipe, whatever the sink does.
    pub fn start(reader: impl Read + Send + 'static, sink: Sink) -> Tee {
        let kept = Arc::new(Mutex::new(Vec::new()));
        let (done, ended) = channel();
        let shared = Arc::clone(&kept);
        std::thread::spawn(move || {
            match sink {
                Sink::Stdout => pump_into(reader, std::io::stdout(), &shared),
                Sink::Stderr => pump_into(reader, std::io::stderr(), &shared),
                Sink::Null => pump_into(reader, std::io::sink(), &shared),
            }
            let _ = done.send(());
        });
        Tee { kept, ended }
    }

    /// Waits up to a short grace period for the stream to close and returns what was kept, as lossy
    /// UTF-8. Call it after the child ended: the stream closes then, unless a process the child left
    /// behind still holds it, in which case this returns what was read so far.
    pub fn finish(self) -> String {
        let _ = self.ended.recv_timeout(GRACE);
        let kept = self.kept.lock().map(|k| k.clone()).unwrap_or_default();
        let start = kept.len().saturating_sub(TAIL_BYTES);
        String::from_utf8_lossy(&kept[start..]).into_owned()
    }
}

/// [`pump_into`] that returns what it kept.
#[cfg(test)]
fn pump(reader: impl Read, writer: impl Write) -> Vec<u8> {
    let kept = Mutex::new(Vec::new());
    pump_into(reader, writer, &kept);
    let mut kept = kept.into_inner().unwrap();
    let start = kept.len().saturating_sub(TAIL_BYTES);
    kept.drain(..start);
    kept
}

/// Reads `reader` to its end, writes every chunk to `writer` and keeps the last bytes in `kept`
/// (at most `2 * TAIL_BYTES` at any time; a caller takes the last [`TAIL_BYTES`]). A write error
/// stops the writing and nothing else: the reading goes on, so the child is never held up by a sink
/// that failed (the runner's own stream may be gone).
fn pump_into(mut reader: impl Read, mut writer: impl Write, kept: &Mutex<Vec<u8>>) {
    let mut buffer = [0u8; 8192];
    let mut writing = true;
    loop {
        let n = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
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
        let tee = Tee::start(reader, Sink::Null);
        let started = std::time::Instant::now();
        let tail = tee.finish();
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "finish waited for the open stream"
        );
        assert_eq!(tail, "partial");
        drop(writer);
    }
}
