//! How a test writes a file that something then runs: a git hook, a stand-in for a program on
//! `PATH`. The unit tests of the crate load this file too (`src/cli/boxes/mod.rs`).

use std::path::Path;

/// Write `text` to `path`, executable, and make its folder. A child writes it: a fork of another
/// test can hold a descriptor of this process open, and the kernel then refuses to run the file
/// (`ETXTBSY`, "Text file busy"). For a hook, git says so on stderr, and `git add` still exits 0.
pub fn write_executable(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    if cfg!(not(unix)) {
        return std::fs::write(path, text).unwrap();
    }
    let wrote = std::process::Command::new("sh")
        .args(["-c", "printf %s \"$2\" > \"$1\" && chmod 755 \"$1\"", "sh"])
        .arg(path)
        .arg(text)
        .status()
        .unwrap();
    assert!(wrote.success(), "{}", path.display());
}
