//! `codescout box`: the commands that need the real binary.
//!
//! Inside a `--lib` test `self_exe()` is the test binary, so what spawns `codescout py` is tested
//! here, on `env!("CARGO_BIN_EXE_codescout")`, with the fixture shape of `tests/cli_py.rs`: state
//! redirected into a scratch directory, the `pip` installer forced, all through `Command::env`
//! and never on the test process (`docs/conventions/test-env-isolation.md`). No test installs a
//! package from the network.
//!
//! Run with: `cargo test --no-default-features --test cli_box`

// Windows: not run, the runner is untested there by design.
#![cfg(unix)]

use std::process::{Command, Output};

struct Fixture {
    _project: tempfile::TempDir,
    state: tempfile::TempDir,
    root: std::path::PathBuf,
}

fn fixture() -> Fixture {
    let project = tempfile::tempdir().unwrap();
    let root = project.path().join("proj");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    std::fs::write(
        root.join(".codescout/project.toml"),
        "[project]\nname = \"t\"\n[security]\nwrite_lock_timeout_secs = 1\n",
    )
    .unwrap();
    let state = tempfile::tempdir().unwrap();
    std::fs::write(state.path().join("workspace.toml"), "").unwrap();
    std::fs::write(state.path().join("no-startup.env"), "").unwrap();
    Fixture {
        _project: project,
        state,
        root,
    }
}

/// `codescout box <args>` in the fixture project.
fn boxed(fx: &Fixture, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_codescout"))
        .arg("box")
        .args(args)
        .current_dir(&fx.root)
        .env("CODESCOUT_PY_INSTALLER", "pip")
        .env("XDG_STATE_HOME", fx.state.path())
        .env("XDG_CACHE_HOME", fx.state.path().join("cache"))
        .env("HOME", fx.state.path())
        .env(
            "LIBRARIAN_WORKSPACE",
            fx.state.path().join("workspace.toml"),
        )
        .env("LIBRARIAN_DB", fx.state.path().join("catalog.db"))
        .env("CODESCOUT_ENV_FILE", fx.state.path().join("no-startup.env"))
        .env("CODESCOUT_QDRANT_URL", "http://127.0.0.1:1")
        .env_remove("LIBRARIAN_EMBED_MODEL")
        .env_remove("LIBRARIAN_EMBED_URL")
        .env_remove("LIBRARIAN_EMBED_API_KEY")
        .output()
        .unwrap()
}

#[test]
fn opening_the_root_creates_no_python_environment() {
    let fx = fixture();
    let out = boxed(&fx, &[]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}\n{:?}", out.stderr);
    assert!(
        stdout.contains("python environment: "),
        "the root names the environment: {stdout}"
    );
    assert!(
        !stdout.contains("python environment: unknown"),
        "`py status` answered: {stdout}"
    );
    assert!(
        !fx.state.path().join("codescout/venvs").exists(),
        "no environment was built under the state directory"
    );
}
/// `git <args>` in `dir`, offline, with an identity so a commit works on any machine.
fn git(dir: &std::path::Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {:?}", out.stderr);
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn the_root_reports_the_branch_the_head_and_the_dirty_count_of_a_real_repository() {
    let fx = fixture();
    // Replace the fixture's empty `.git` folder by a real repository: one commit, one dirty file.
    std::fs::remove_dir_all(fx.root.join(".git")).unwrap();
    git(&fx.root, &["init", "-q", "-b", "trunk"]);
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "first"]);
    std::fs::write(fx.root.join("dirty.txt"), "x").unwrap();
    let head = git(&fx.root, &["rev-parse", "--short", "HEAD"]);

    let out = boxed(&fx, &[]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("branch: trunk\n"), "{stdout}");
    assert!(stdout.contains(&format!("head: {head}\n")), "{stdout}");
    assert!(stdout.contains("dirty paths: 1\n"), "{stdout}");
}

#[test]
fn a_collection_box_opens_through_the_binary() {
    let fx = fixture();
    let dir = fx.root.join("docs/trackers/ledgers/l");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("readme.md"),
        "---\ntitle: L\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n---\nBody.\n",
    )
    .unwrap();
    let scripts = fx.root.join(".codescout/scripts/l");
    std::fs::create_dir_all(&scripts).unwrap();
    std::fs::write(scripts.join("file.py"), "\"\"\"File one.\"\"\"\n").unwrap();
    let out = boxed(&fx, &["l"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("- file: File one.\n"), "{stdout}");
    let out = boxed(&fx, &["nope"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("NOT SHOWN — "));
    assert!(!fx.state.path().join("codescout/venvs").exists());
}
