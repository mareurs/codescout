//! `codescout onboard` through the built binary: it prints what the `onboarding` tool answers.
//! No ambient HOME, XDG or CODESCOUT_* decides the result: the child gets its own HOME and
//! config dirs (docs/conventions/test-env-isolation.md).

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Output};

/// The repo's root, kept inside a folder of its own that lives as long as the value.
struct Repo {
    _outer: tempfile::TempDir,
    path: std::path::PathBuf,
}

impl Repo {
    fn path(&self) -> &Path {
        &self.path
    }
}

/// A git repo with one Rust source file and a `.codescout/project.toml` that names no
/// embeddings backend to contact.
fn repo() -> (Repo, tempfile::TempDir) {
    // The repo sits in its own folder: the name scan reads the repo's parent, which must hold
    // only what the test put there.
    let outer = tempfile::tempdir().unwrap();
    let path = outer.path().join("repo");
    std::fs::create_dir_all(&path).unwrap();
    let dir = Repo {
        _outer: outer,
        path,
    };
    let home = tempfile::tempdir().unwrap();
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(git.status.success(), "git init failed");
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/lib.rs"), "pub fn a() {}\n").unwrap();
    std::fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    (dir, home)
}

fn onboard(dir: &Path, home: &Path, flags: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_codescout"))
        .arg("onboard")
        .arg("--project")
        .arg(dir)
        .args(flags)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("LIBRARIAN_WORKSPACE", home.join("no-workspace.toml"))
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> String {
    assert!(
        out.status.success(),
        "exit {:?}: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    // The answer blocks only: the engines' guide blocks are an MCP-session affair.
    assert!(!text.contains("auto-injected get_guide"), "{text}");
    text
}

/// Every file under `.codescout/` with its bytes.
fn listing(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, at: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(rd) = std::fs::read_dir(at) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                let rel = p.strip_prefix(base).unwrap().display().to_string();
                out.insert(rel, std::fs::read(&p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, &dir.join(".codescout"), &mut out);
    out
}

#[test]
fn cli_onboard_on_a_fresh_project_prints_the_instructions() {
    let (dir, home) = repo();
    let text = stdout(&onboard(dir.path(), home.path(), &[]));
    // The first block is the answer; guide blocks may follow it.
    let v: serde_json::Value = serde_json::Deserializer::from_str(&text)
        .into_iter::<serde_json::Value>()
        .next()
        .expect("a first block")
        .unwrap_or_else(|e| panic!("stdout does not start with JSON ({e}): {text}"));
    assert!(v.get("instructions").is_some(), "no `instructions`: {v}");
}

#[test]
fn cli_onboard_on_an_onboarded_project_prints_one_status_line() {
    let (dir, home) = repo();
    stdout(&onboard(dir.path(), home.path(), &[]));
    let before = listing(dir.path());
    let text = stdout(&onboard(dir.path(), home.path(), &[]));
    // The status line, then the repo-name line, and nothing else.
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert!(lines[0].starts_with("Already onboarded."), "{text}");
    assert!(
        lines[1].contains("repo_name") || lines[1].contains("repo name"),
        "{text}"
    );
    assert_eq!(before, listing(dir.path()), "a second onboard wrote files");
}

#[test]
fn cli_onboard_repo_name_writes_repo_toml() {
    let (dir, home) = repo();
    stdout(&onboard(
        dir.path(),
        home.path(),
        &["--repo-name", "my-repo"],
    ));
    let toml = std::fs::read_to_string(dir.path().join(".codescout/repo.toml"))
        .expect("repo.toml at the git root");
    assert!(toml.contains("my-repo"), "{toml}");
}

/// A name chosen with `--repo-name` is checked against the other checkouts next to the repo:
/// one that already uses it is reported as a collision.
#[test]
fn cli_onboard_repo_name_reports_a_checkout_that_uses_the_name() {
    let (dir, home) = repo();
    let other = dir.path().parent().unwrap().join("other");
    std::fs::create_dir_all(other.join(".codescout")).unwrap();
    std::fs::write(other.join(".codescout/repo.toml"), "name = \"my-repo\"\n").unwrap();
    std::fs::write(other.join(".codescout/project.toml"), "").unwrap();
    for args in [&["init", "-q"][..], &["add", "-A"][..]] {
        let out = Command::new("git")
            .args(args)
            .current_dir(&other)
            .output()
            .unwrap();
        assert!(out.status.success());
    }
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "-m",
            "x",
        ])
        .current_dir(&other)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout(&onboard(
        dir.path(),
        home.path(),
        &["--repo-name", "my-repo"],
    ));
    assert!(text.contains("collisions"), "{text}");
    assert!(text.contains("other"), "{text}");
}
