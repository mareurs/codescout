//! `codescout concept-replay`: JSONL in, one verdict line out per input line, never `usage.db`.

use std::io::Write;
use std::process::{Command, Stdio};

fn replay(project: &std::path::Path, input: &str) -> Vec<serde_json::Value> {
    replay_with(project, input.as_bytes(), &[])
}

fn replay_with(project: &std::path::Path, input: &[u8], extra: &[&str]) -> Vec<serde_json::Value> {
    let state = tempfile::tempdir().unwrap();
    std::fs::write(state.path().join("no-startup.env"), "").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_codescout"))
        .args(["concept-replay", "--project", project.to_str().unwrap()])
        .args(extra)
        .env("XDG_STATE_HOME", state.path())
        .env("CODESCOUT_ENV_FILE", state.path().join("no-startup.env"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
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

const CONCEPT: &str = r#"{"id":"c","source":"mcp_grep","input":{"pattern":"route|forward|resume"},"hits":null,"force_search":FORCE}"#;
const VETOED: &str = r#"{"id":"v","source":"mcp_grep","input":{"pattern":"CREATE TABLE"},"hits":null,"force_search":false}"#;

/// Row count of `tool_calls`, read through a read-only connection.
fn tool_call_rows(db: &std::path::Path) -> i64 {
    let conn =
        rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    conn.query_row("SELECT count(*) FROM tool_calls", [], |r| r.get(0))
        .unwrap()
}

// mutation: make the replay open usage.db and record a row (a read-write open or an insert).
#[test]
fn a_searching_replay_leaves_a_valid_usage_db_untouched() {
    let project = tempfile::tempdir().unwrap();
    let cs = project.path().join(".codescout");
    std::fs::create_dir_all(&cs).unwrap();
    std::fs::write(
        cs.join("project.toml"),
        "[project]\nname = \"t\"\n\n[embeddings]\nurl = \"http://127.0.0.1:9/v1\"\n",
    )
    .unwrap();
    let db = cs.join("usage.db");
    {
        let conn = codescout::usage::db::open_db(project.path()).unwrap();
        conn.execute(
            "INSERT INTO tool_calls (tool_name, latency_ms, outcome) VALUES ('seed', 1, 'ok')",
            [],
        )
        .unwrap();
    }
    // WAL mode may leave side files after the last connection closes; clear them so their
    // absence after the replay means something.
    for side in ["usage.db-wal", "usage.db-shm"] {
        let _ = std::fs::remove_file(cs.join(side));
    }
    let before = std::fs::read(&db).unwrap();
    assert_eq!(tool_call_rows(&db), 1);
    let _ = std::fs::remove_file(cs.join("usage.db-wal"));
    let _ = std::fs::remove_file(cs.join("usage.db-shm"));

    let input = format!("{}\n", CONCEPT.replace("FORCE", "false"));
    let lines = replay_with(
        project.path(),
        input.as_bytes(),
        &["--search-min-score", "0.0"],
    );
    assert_ne!(lines[0]["outcome"], "not_concept", "{lines:?}");

    assert_eq!(
        std::fs::read(&db).unwrap(),
        before,
        "usage.db bytes changed"
    );
    assert!(!cs.join("usage.db-wal").exists(), "usage.db-wal appeared");
    assert!(!cs.join("usage.db-shm").exists(), "usage.db-shm appeared");
    assert_eq!(tool_call_rows(&db), 1, "a row was recorded");
}

// mutation: ignore --search-min-score, or ignore force_search, in the policy.
#[test]
fn the_policy_follows_the_minimum_score_and_the_force_flag() {
    let project = tempfile::tempdir().unwrap();
    let cs = project.path().join(".codescout");
    std::fs::create_dir_all(&cs).unwrap();
    std::fs::write(
        cs.join("project.toml"),
        "[project]\nname = \"t\"\n\n[embeddings]\nurl = \"http://127.0.0.1:9/v1\"\n",
    )
    .unwrap();
    let input = format!(
        "{}\n{}\n",
        CONCEPT.replace("FORCE", "false"),
        CONCEPT.replace("FORCE", "true").replace("\"c\"", "\"f\"")
    );
    let lines = replay_with(
        project.path(),
        input.as_bytes(),
        &["--search-min-score", "9"],
    );
    assert_eq!(lines[0]["outcome"], "not_concept", "{lines:?}");
    assert_ne!(lines[1]["outcome"], "not_concept", "{lines:?}");
}

// mutation: drop detector_version from the unparsed or the error line.
#[test]
fn every_line_carries_the_detector_version() {
    let project = tempfile::tempdir().unwrap();
    let input = concat!(
        r#"{"id":"b","source":"run_command","input":{"command":"ls"}}"#,
        "\n",
        "not json\n",
    );
    let lines = replay(project.path(), input);
    assert_eq!(lines.len(), 2);
    for l in &lines {
        assert!(l["detector_version"].is_u64(), "{l}");
    }
}

// mutation: skip blank lines, or abort on a non-UTF-8 line.
#[test]
fn blank_and_non_utf8_lines_give_error_lines_and_the_run_continues() {
    let project = tempfile::tempdir().unwrap();
    let mut input = b"\n\xff\xfe{\n".to_vec();
    input.extend_from_slice(VETOED.as_bytes());
    input.push(b'\n');
    let lines = replay_with(project.path(), &input, &[]);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0]["error"].is_string());
    assert!(lines[1]["error"].is_string());
    assert_eq!(lines[2]["id"], "v");
    assert_eq!(lines[2]["vetoed"], true);
}

// mutation: drop the lenient id or force_search handling.
#[test]
fn a_numeric_id_is_stringified_and_force_search_is_lenient() {
    let project = tempfile::tempdir().unwrap();
    let cs = project.path().join(".codescout");
    std::fs::create_dir_all(&cs).unwrap();
    std::fs::write(
        cs.join("project.toml"),
        "[project]\nname = \"t\"\n\n[embeddings]\nurl = \"http://127.0.0.1:9/v1\"\n",
    )
    .unwrap();
    let input = concat!(
        r#"{"id":7,"source":"mcp_grep","input":{"pattern":"route|forward|resume"},"hits":null,"force_search":"true"}"#,
        "\n"
    );
    let lines = replay_with(
        project.path(),
        input.as_bytes(),
        &["--search-min-score", "9"],
    );
    assert_eq!(lines[0]["id"], "7");
    assert_ne!(lines[0]["outcome"], "not_concept", "{lines:?}");
}
