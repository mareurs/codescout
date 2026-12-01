//! A crate of this workspace whose `src/` changed since the last release tag must carry a new version.
//!
//! `Cargo.toml` depends on `codescout-embed` by path **and** by version. A packaged `codescout` drops the
//! path and takes the published crate of that version. When the in-tree crate gains public API and keeps
//! its version, the packaged build fails against the published one (six unresolved items, measured
//! 2026-11-23), and `cargo publish -p codescout-embed` is refused for a version already uploaded. Every
//! gate command builds from the working tree, where the path wins, so none of them can see it.
//!
//! **The oracle is git.** The test asks git for the last `v*` tag, for the commits of `<crate>/src` since
//! then, and for the crate's version at the tag. It does not reimplement any of that.
//!
//! A change outside `src/` (tests, docs, the readme) does not need a new version, and a test module inside
//! `src/` does: the test cannot tell the two apart, and the fix for a false alarm is one edit.
//!
//! **What a green result means.** With no tag reachable (a shallow clone) or no git repository, the check
//! has nothing to compare and says so on stderr instead of passing in silence. The controls below run the
//! same check on a repository the test builds, so the check is known to be able to fail.

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Ok,
    /// The check had nothing to compare; the string says why.
    Skipped(String),
    Stale {
        tag: String,
        version: String,
        commits: usize,
    },
}

/// Run git in `repo`; `None` when it cannot start or exits non-zero. Hooks and signing are off, so a test
/// repository never runs the hooks of the machine it runs on.
fn git(repo: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "tag.gpgsign=false",
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The `version` of the `[package]` table. A `version = ` in a dependency table does not count.
fn version_of(manifest: &str) -> Option<String> {
    let mut in_package = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package {
            if let Some(rest) = line.strip_prefix("version") {
                let value = rest.trim_start().strip_prefix('=')?.trim();
                return Some(value.trim_matches('"').to_string());
            }
        }
    }
    None
}

fn check(repo: &Path, crate_dir: &str) -> Verdict {
    if git(repo, &["rev-parse", "--git-dir"]).is_none() {
        return Verdict::Skipped("no git repository".into());
    }
    let Some(tag) = git(
        repo,
        &["describe", "--tags", "--abbrev=0", "--match", "v[0-9]*"],
    ) else {
        return Verdict::Skipped(
            "no release tag (v*) is reachable; a shallow clone has none".into(),
        );
    };
    let src = format!("{crate_dir}/src");
    let range = format!("{tag}..HEAD");
    let commits: usize = git(repo, &["rev-list", "--count", &range, "--", &src])
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    if commits == 0 {
        return Verdict::Ok;
    }
    let at_tag = git(repo, &["show", &format!("{tag}:{crate_dir}/Cargo.toml")]);
    let Some(at_tag) = at_tag.as_deref().and_then(version_of) else {
        // The crate did not exist at the tag: nothing of it was released.
        return Verdict::Ok;
    };
    let Some(now) = std::fs::read_to_string(repo.join(crate_dir).join("Cargo.toml"))
        .ok()
        .as_deref()
        .and_then(version_of)
    else {
        return Verdict::Skipped(format!("{crate_dir}/Cargo.toml has no [package] version"));
    };
    if now == at_tag {
        Verdict::Stale {
            tag,
            version: now,
            commits,
        }
    } else {
        Verdict::Ok
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The publishable crates under `crates/`: a directory with a `Cargo.toml` that does not say
/// `publish = false`.
fn crates() -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(repo_root().join("crates"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let manifest = std::fs::read_to_string(e.path().join("Cargo.toml")).ok()?;
            let published = !manifest
                .lines()
                .any(|l| l.split_whitespace().collect::<String>() == "publish=false");
            published.then(|| format!("crates/{}", e.file_name().to_string_lossy()))
        })
        .collect();
    out.sort();
    out
}

#[test]
fn a_crate_that_changed_since_the_last_tag_has_a_new_version() {
    let root = repo_root();
    let found = crates();
    assert!(
        found.iter().any(|c| c == "crates/codescout-embed"),
        "the scan found no codescout-embed, so this test would check nothing: {found:?}"
    );
    for c in &found {
        match check(&root, c) {
            Verdict::Ok => {}
            Verdict::Skipped(why) => eprintln!("embed_crate_version: {c} not checked: {why}"),
            Verdict::Stale {
                tag,
                version,
                commits,
            } => panic!(
                "{c} has {commits} commit(s) in src/ since {tag} and its version is still {version}, the \
                 version at that tag. Bump `version` in {c}/Cargo.toml and the `version` requirement on \
                 it in Cargo.toml, and publish the crate first at the next release (docs/RELEASE.md). \
                 If the change touched only a test module in src/, the bump is still needed: the \
                 package ships src/."
            ),
        }
    }
}

// ---- controls: the same check on a repository the test builds --------------------------------------

const MANIFEST: &str =
    "[package]\nname = \"c\"\nversion = \"0.2.0\"\n\n[dependencies]\nx = { version = \"9.9.9\" }\n";

/// A repository with one crate `crates/c`, committed and tagged `v1.0.0`.
fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    std::fs::create_dir_all(repo.join("crates/c/src")).unwrap();
    std::fs::write(repo.join("crates/c/Cargo.toml"), MANIFEST).unwrap();
    std::fs::write(repo.join("crates/c/src/lib.rs"), "pub fn a() {}\n").unwrap();
    git(repo, &["init", "-q"]).expect("git init");
    git(repo, &["add", "-A"]).unwrap();
    git(repo, &["commit", "-q", "-m", "first"]).expect("commit");
    git(repo, &["tag", "v1.0.0"]).expect("tag");
    dir
}

fn commit_all(repo: &Path, message: &str) {
    git(repo, &["add", "-A"]).unwrap();
    git(repo, &["commit", "-q", "-m", message]).expect("commit");
}

#[test]
fn control_a_changed_src_with_the_same_version_is_stale() {
    let dir = fixture();
    std::fs::write(
        dir.path().join("crates/c/src/lib.rs"),
        "pub fn a() {}\npub fn b() {}\n",
    )
    .unwrap();
    commit_all(dir.path(), "add b");
    assert_eq!(
        check(dir.path(), "crates/c"),
        Verdict::Stale {
            tag: "v1.0.0".into(),
            version: "0.2.0".into(),
            commits: 1
        }
    );
}

#[test]
fn control_a_version_bump_clears_it() {
    let dir = fixture();
    std::fs::write(
        dir.path().join("crates/c/src/lib.rs"),
        "pub fn a() {}\npub fn b() {}\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("crates/c/Cargo.toml"),
        MANIFEST.replace("0.2.0", "0.2.1"),
    )
    .unwrap();
    commit_all(dir.path(), "add b, bump");
    assert_eq!(check(dir.path(), "crates/c"), Verdict::Ok);
}

#[test]
fn control_a_change_outside_src_does_not_need_a_version() {
    let dir = fixture();
    std::fs::create_dir_all(dir.path().join("crates/c/tests")).unwrap();
    std::fs::write(
        dir.path().join("crates/c/tests/t.rs"),
        "#[test] fn t() {}\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("README.md"), "x\n").unwrap();
    commit_all(dir.path(), "tests and readme");
    assert_eq!(check(dir.path(), "crates/c"), Verdict::Ok);
}

#[test]
fn control_a_crate_that_is_new_since_the_tag_needs_no_bump() {
    let dir = fixture();
    std::fs::create_dir_all(dir.path().join("crates/d/src")).unwrap();
    std::fs::write(
        dir.path().join("crates/d/Cargo.toml"),
        MANIFEST.replace("\"c\"", "\"d\""),
    )
    .unwrap();
    std::fs::write(dir.path().join("crates/d/src/lib.rs"), "pub fn d() {}\n").unwrap();
    commit_all(dir.path(), "new crate");
    assert_eq!(check(dir.path(), "crates/d"), Verdict::Ok);
}

#[test]
fn control_no_tag_is_skipped_and_the_reason_names_the_tag() {
    let dir = fixture();
    git(dir.path(), &["tag", "-d", "v1.0.0"]).unwrap();
    match check(dir.path(), "crates/c") {
        Verdict::Skipped(why) => assert!(why.contains("tag"), "{why}"),
        other => panic!("expected Skipped, got {other:?}"),
    }
}

#[test]
fn control_no_git_repository_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    // A temp dir under a repository would find that one; `GIT_CEILING_DIRECTORIES` is not set by the
    // test, so the assertion allows either answer and only rules out a pass.
    assert_ne!(check(dir.path(), "crates/c"), Verdict::Ok);
}

#[test]
fn the_version_is_the_package_table_not_a_dependency() {
    assert_eq!(version_of(MANIFEST).as_deref(), Some("0.2.0"));
    assert_eq!(version_of("[dependencies]\nx = \"1\"\n"), None);
    assert_eq!(
        version_of("[package]\nversion = \"3.4.5\"\n").as_deref(),
        Some("3.4.5")
    );
}
