//! End to end: the built `codescout` binary's `anchors` command, its wiring in `main` and its
//! exit codes. The logic is covered in `src/cli/anchors.rs`.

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

fn anchors(dir: &Path, doc: &str, flags: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_codescout"))
        .arg("anchors")
        .arg(doc)
        .args(flags)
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

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    for (rel, text) in [
        ("docs/superpowers/specs/s.md", "# S\n"),
        ("docs/notes.md", "# n\n"),
    ] {
        let p = dir.path().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-q", "-m", "init"]);
    dir
}

#[test]
fn a_spec_with_no_anchors_exits_0_and_says_so() {
    let dir = repo();
    let out = anchors(dir.path(), "docs/superpowers/specs/s.md", &[]);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("no anchors"));
}

#[test]
fn a_document_outside_scope_exits_2_with_not_done() {
    let dir = repo();
    let out = anchors(dir.path(), "docs/notes.md", &[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("NOT DONE — "));
}

#[test]
fn dropping_a_gone_anchor_preserves_the_hash_of_a_changed_anchor() {
    let dir = repo();
    let root = dir.path();
    let spec = "docs/superpowers/specs/s.md";
    let kept = "docs/notes.md";
    let gone = "docs/other.md";
    std::fs::write(root.join(gone), "# Old material\n").unwrap();
    git(root, &["add", "--", gone]);
    git(root, &["commit", "-qm", "add old material"]);
    let out = anchors(root, spec, &["--anchor", kept, "--anchor", gone]);
    assert!(out.status.success(), "{out:?}");
    let before = std::fs::read_to_string(root.join(spec)).unwrap();
    let kept_line = before
        .lines()
        .find(|line| line.contains("docs/notes.md sha256:"))
        .unwrap();

    std::fs::write(root.join(kept), "# Revised material\n").unwrap();
    git(root, &["add", "--", kept]);
    git(root, &["rm", "--", gone]);
    git(
        root,
        &["commit", "-qm", "revise one target and remove the other"],
    );
    let out = anchors(root, spec, &[]);
    let status = String::from_utf8_lossy(&out.stdout);
    assert!(status.contains("docs/notes.md changed"), "{status}");
    assert!(status.contains("docs/other.md gone"), "{status}");

    let out = anchors(root, spec, &["--drop", gone, "--drop", "docs/unknown.md"]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let refusal = String::from_utf8_lossy(&out.stdout);
    assert!(refusal.contains("docs/unknown.md"), "{out:?}");
    assert_eq!(std::fs::read_to_string(root.join(spec)).unwrap(), before);

    for other in [&["--anchor", kept][..], &["--reaffirm"][..]] {
        let flags = [&["--drop", gone][..], other].concat();
        let out = anchors(root, spec, &flags);
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        assert_eq!(std::fs::read_to_string(root.join(spec)).unwrap(), before);
    }

    let out = anchors(root, spec, &["--drop", "./docs/other.md", "--json"]);
    assert!(out.status.success(), "{out:?}");
    let response: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(response["wrote"], serde_json::json!([kept]));
    let after = std::fs::read_to_string(root.join(spec)).unwrap();
    assert!(after.lines().any(|line| line == kept_line), "{after}");
    assert!(!after.contains(gone), "{after}");
    let out = anchors(root, spec, &[]);
    let status = String::from_utf8_lossy(&out.stdout);
    assert!(status.contains("docs/notes.md changed"), "{status}");

    let out = anchors(root, spec, &["--drop", kept]);
    assert!(out.status.success(), "{out:?}");
    let after = std::fs::read_to_string(root.join(spec)).unwrap();
    assert!(!after.contains("anchors:"), "{after}");
    assert!(after.ends_with("# S\n"), "{after}");
}

/// `--anchor` replaces the whole list. An agent that wants to add one anchor and gives only that one
/// loses the others, and the answer said only `wrote 1 anchor(s)`. The answer names what was dropped
/// and says how to keep it; a call that drops nothing says nothing about dropping.
/// docs/boxes/quality/frictions/2026-12-13-codescout-anchors-anchor-replaces-the-whole-list-and-its.md
#[test]
fn replacing_the_anchors_names_the_ones_it_drops() {
    let dir = repo();
    let root = dir.path();
    let spec = "docs/superpowers/specs/s.md";
    let (first, second) = ("docs/notes.md", "docs/other.md");
    std::fs::write(root.join(second), "# Other\n").unwrap();
    git(root, &["add", "--", second]);
    git(root, &["commit", "-qm", "add other"]);
    let out = anchors(root, spec, &["--anchor", first, "--anchor", second]);
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(!said.contains("dropped"), "nothing was dropped: {said}");

    let out = anchors(root, spec, &["--anchor", first]);
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.contains("dropped") && said.contains(second),
        "the answer must name the anchor it dropped: {said}"
    );
    assert!(
        !said.contains(&format!("dropped {first}")) && !said.contains(&format!(": {first}")),
        "the anchor that stayed is not named as dropped: {said}"
    );
    let out = anchors(root, spec, &["--anchor", first, "--json"]);
    let said: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(said["dropped"], serde_json::json!([]), "{said}");
}
