//! End to end: the built `codescout transcripts` verbs. Env is set on the child process only.

use std::path::Path;
use std::process::{Command, Output};

fn run(dir: &Path, roots: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_codescout"))
        .arg("transcripts")
        .args(args)
        .env("CODESCOUT_TRANSCRIPTS_DIR", dir)
        .env("CODESCOUT_TRANSCRIPTS_ROOTS", roots)
        .output()
        .unwrap()
}

fn rec(uuid: &str, kind: &str, n: usize) -> String {
    let origin = if kind == "user" {
        r#""origin":{"kind":"human"},"#
    } else {
        ""
    };
    format!(
        r#"{{"type":"{kind}","uuid":"{uuid}","timestamp":"2026-12-01T21:03:{n:02}.000Z","cwd":"/w","gitBranch":"main",{origin}"message":{{"content":"typed text number {n} is long enough"}}}}"#
    )
}

#[test]
fn sync_creates_the_project_file_and_ignores_meta() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("out");
    let roots = tmp.path().join(".claude").join("projects");
    std::fs::create_dir_all(roots.join("proj")).unwrap();
    let mut text = String::new();
    for i in 0..4 {
        let kind = if i % 2 == 0 { "user" } else { "assistant" };
        text.push_str(&rec(
            &format!("{i:08x}-0000-0000-0000-000000000000"),
            kind,
            i,
        ));
        text.push('\n');
    }
    std::fs::write(roots.join("proj").join("s1.jsonl"), text).unwrap();

    let o = run(&out, &roots, &["sync", "--no-index"]);
    assert!(
        o.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["extracted"]["turns_written"], 4);
    assert_eq!(v["extracted"]["sources"], 1);
    assert!(v["index"].is_null(), "{v}");

    let project = std::fs::read_to_string(out.join(".codescout").join("project.toml")).unwrap();
    assert_eq!(
        project,
        "[project]\nname = \"transcripts\"\nlanguages = [\"markdown\"]\n\n[embeddings]\nmodel = \"CodeRankEmbed\"\n\n[ignored_paths]\npatterns = [\".meta/**\"]\n"
    );
    let seg = out
        .join("claude-code")
        .join(".claude")
        .join("proj")
        .join("s1.0001.md");
    assert!(seg.is_file(), "missing {}", seg.display());
    assert!(out.join(".meta").is_dir());
}

#[test]
fn search_on_an_unindexed_directory_prints_a_note_and_exits_0() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("nothing-here");
    let o = run(&out, tmp.path(), &["search", "anything"]);
    assert!(
        o.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["hits"], serde_json::json!([]));
    assert_eq!(
        v["note"],
        format!(
            "no transcript index at {}: run `codescout transcripts sync`",
            out.display()
        )
    );
}

#[test]
fn an_unknown_speaker_is_refused_with_the_two_valid_values() {
    let tmp = tempfile::tempdir().unwrap();
    let o = run(
        &tmp.path().join("out"),
        tmp.path(),
        &["search", "x", "--speaker", "robot"],
    );
    assert_eq!(o.status.code(), Some(1));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("robot"), "{err}");
    assert!(err.contains("operator") && err.contains("agent"), "{err}");
}

#[test]
fn sync_with_a_profile_filter_extracts_only_that_profile() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("out");
    let a = tmp.path().join(".claude").join("projects");
    let b = tmp.path().join(".claude-albert").join("projects");
    for (root, id) in [(&a, 1usize), (&b, 2)] {
        std::fs::create_dir_all(root.join("proj")).unwrap();
        let line = rec(&format!("{id:08x}-0000-0000-0000-000000000000"), "user", id);
        std::fs::write(root.join("proj").join(format!("s{id}.jsonl")), line + "\n").unwrap();
    }
    let roots = std::env::join_paths([&a, &b]).unwrap();
    let o = run(
        &out,
        Path::new(&roots),
        &["sync", "--no-index", "--profile", ".claude-albert"],
    );
    assert!(
        o.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["extracted"]["sources"], 1);
    assert_eq!(v["extracted"]["turns_written"], 1);
    assert_eq!(v["extracted"]["excluded_sources"], 0);
    let base = out.join("claude-code");
    assert!(base.join(".claude-albert/proj/s2.0001.md").is_file());
    assert!(!base.join(".claude").exists());
}
