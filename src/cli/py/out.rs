//! The runner's own output, lost when its stream is gone.
//!
//! `eprintln!` and `println!` panic when the write fails. The write fails when stderr or stdout is
//! a pipe whose reader has closed (the Rust runtime ignores SIGPIPE, so the answer is EPIPE), as in
//! `codescout py status | head -0`, or a terminal that hung up. The release build then aborts and
//! the debug build exits 101, in place of the run's own exit code and after the work is done. These
//! functions drop the line instead. Only the runner's own lines go through them: a script writes to
//! the streams it inherited.

use std::fmt::Arguments;
use std::io::Write;

/// One line on stderr, lost when stderr cannot take it.
pub(super) fn eprintln_or_lose(line: Arguments<'_>) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// One line on stdout, lost when stdout cannot take it.
pub(super) fn println_or_lose(line: Arguments<'_>) {
    let _ = writeln!(std::io::stdout(), "{line}");
}

/// A text on stdout as it is, with no line end added, lost when stdout cannot take it.
pub(super) fn print_or_lose(text: &str) {
    let _ = write!(std::io::stdout(), "{text}");
}
