//! The runner's own output, and what happens when its stream cannot take it.
//!
//! `eprintln!` and `println!` panic when the write fails. A write fails when the stream is a pipe
//! whose reader has closed (the Rust runtime ignores SIGPIPE, so the answer is EPIPE), as in
//! `codescout py status | head -0`, when it is a terminal that hung up, and when the disk is full.
//! The release build then aborts and the debug build exits 101, in place of the run's own exit code
//! and after the work is done. Only the runner's own lines go through these functions: a script
//! writes to the streams it inherited.
//!
//! The two streams are not treated alike. A line on stderr is a diagnostic: it is lost whatever the
//! error, and the run keeps its exit code. A line on stdout is the answer of `status` and `clean`:
//! only a reader that went away is lost (`status | head -0` is a routine pipeline). Any other
//! error is returned, so `status > file` on a full disk fails instead of leaving an empty file.

use std::fmt::Arguments;
use std::io::{self, Write};

/// One line on stderr, lost when stderr cannot take it, whatever the error.
pub(super) fn eprintln_or_lose(line: Arguments<'_>) {
    let _ = writeln!(io::stderr(), "{line}");
}

/// One line on stdout. `Ok` when the reader has gone away; any other write error is returned.
pub(super) fn stdout_line(line: Arguments<'_>) -> io::Result<()> {
    reader_gone_is_ok(writeln!(io::stdout(), "{line}"))
}

/// A text on stdout as it is, with no line end added. `Ok` when the reader has gone away; any other
/// write error is returned.
pub(super) fn stdout_text(text: &str) -> io::Result<()> {
    reader_gone_is_ok(write!(io::stdout(), "{text}"))
}

/// A reader that closed its end is the one stdout error that is not a failure of the run.
fn reader_gone_is_ok(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        other => other,
    }
}
