//! `codescout concept-replay`: JSONL in, one verdict line out per input line, never `usage.db`.

use std::io::Write;
use std::process::{Command, Stdio};

fn replay(project: &std::path::Path, input: &str) -> Vec<serde_json::Value> {
    let state = tempfile::tempdir().unwrap();
    std::fs::write(state.path().join("no-startup.env"), "").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_codescout"))
        .args(["concept-replay", "--project", project.to_str().unwrap()])
        .env("XDG_STATE_HOME", state.path())
        .env("CODESCOUT_ENV_FILE", state.path().join("no-startup.env"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "exit {:?}, stderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("bad line {l:?}: {e}")))
        .collect()
}

#[test]
fn replay_reports_a_veto_and_a_parse_failure() {
    let project = tempfile::tempdir().unwrap();
    let input = concat!(
        r#"{"id":"a","source":"mcp_grep","input":{"pattern":"CREATE TABLE"},"hits":null,"force_search":false}"#,
        "\n",
        r#"{"id":"b","source":"run_command","input":{"command":"ls"},"hits":null,"force_search":false}"#,
        "\n",
    );
    let lines = replay(project.path(), input);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0]["id"], "a");
    assert_eq!(lines[0]["parsed"], true);
    assert_eq!(lines[0]["vetoed"], true);
    assert_eq!(lines[0]["reason"], "all_caps");
    assert_eq!(lines[0]["outcome"], "not_concept");
    assert_eq!(lines[1]["id"], "b");
    assert_eq!(lines[1]["parsed"], false);
    assert!(
        !project.path().join(".codescout/usage.db").exists(),
        "the replay must never open usage.db"
    );
}

#[test]
fn a_malformed_line_gets_an_error_line_and_the_run_continues() {
    let project = tempfile::tempdir().unwrap();
    let input = concat!(
        "not json\n",
        r#"{"id":"k","source":"bogus","input":{}}"#,
        "\n",
        r#"{"id":"c","source":"mcp_grep","input":{"pattern":"CREATE TABLE"},"hits":null,"force_search":false}"#,
        "\n",
    );
    let lines = replay(project.path(), input);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0]["id"].is_null());
    assert!(lines[0]["error"].is_string());
    assert_eq!(lines[1]["id"], "k");
    assert!(lines[1]["error"].is_string());
    assert_eq!(lines[2]["id"], "c");
    assert_eq!(lines[2]["vetoed"], true);
}
