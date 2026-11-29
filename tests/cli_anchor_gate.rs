//! End to end: the built `codescout` binary's `anchor-gate` command, its wiring in `main` and its
//! exit codes. The logic is covered in `src/cli/anchor_gate.rs`.

use std::path::Path;
use std::process::{Command, Output};

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn codescout(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_codescout"))
        .args(args)
        .arg("--project")
        .arg(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .unwrap()
}

fn write(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

const A_RS: &str = "fn f() {\n    let x = 1;\n}\n\nfn g() {}\n";
const SPEC: &str = "docs/superpowers/specs/s.md";

/// A repo whose spec is anchored at `src/a.rs#f`, all committed.
fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    write(dir.path(), "src/a.rs", A_RS);
    write(dir.path(), SPEC, "---\nstatus: draft\n---\n\n# S\n");
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-q", "-m", "init"]);
    let out = codescout(dir.path(), &["anchors", SPEC, "--anchor", "src/a.rs#f"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-q", "-m", "anchor"]);
    dir
}

#[test]
fn a_removed_anchored_function_exits_1_with_the_warning() {
    let dir = repo();
    write(dir.path(), "src/a.rs", "fn g() {}\n");
    git(dir.path(), &["add", "--", "src/a.rs"]);
    let out = codescout(dir.path(), &["anchor-gate", "--staged"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(
        stdout.contains("src/a.rs#f") && stdout.contains(SPEC),
        "{stdout}"
    );
}

#[test]
fn a_body_change_exits_0() {
    let dir = repo();
    write(
        dir.path(),
        "src/a.rs",
        &A_RS.replace("let x = 1", "let x = 2"),
    );
    git(dir.path(), &["add", "--", "src/a.rs"]);
    let out = codescout(dir.path(), &["anchor-gate", "--staged"]);
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn without_staged_it_exits_2_with_not_checked() {
    let dir = repo();
    let out = codescout(dir.path(), &["anchor-gate"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("NOT CHECKED — "));
}

#[test]
fn a_commit_replay_exits_1_for_a_removal_and_clap_refuses_both_modes() {
    let dir = repo();
    write(dir.path(), "src/a.rs", "fn g() {}\n");
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-q", "-m", "remove f"]);
    let out = codescout(dir.path(), &["anchor-gate", "--commit", "HEAD"]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("src/a.rs#f"));
    let both = codescout(dir.path(), &["anchor-gate", "--staged", "--commit", "HEAD"]);
    assert_eq!(both.status.code(), Some(2), "clap's usage error is exit 2");
    assert!(!String::from_utf8_lossy(&both.stderr).is_empty());
}
