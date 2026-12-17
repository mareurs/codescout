//! Integration tests for OSS boundary CLI contracts:
//! - Side-effect-free `--json` box reads on uninitialized repos
//! - Built-in `rulings` template targeting `knowledge/mining/rulings`
//! - Enriched `list`/`show`/`decisions`/`timeline` JSON fields + `READ_SCHEMA_VERSION`
//! - `now` and `close` on git-ignored collections (`live/sessions`)
//! - `codescout symbols --json <path>` with empty `PATH`
//! - `codescout box umbrella --json` for main checkouts, linked worktrees, and outside repos
//! - `codescout start --locked-project` startup refusal without `-p`

use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::Value;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_codescout")
}

fn git(dir: &Path, args: &[&str]) {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    for var in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_COMMON_DIR",
        "GIT_PREFIX",
    ] {
        cmd.env_remove(var);
    }
    let out = cmd.output().expect("spawn git");
    assert!(
        out.status.success(),
        "git {args:?} failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn init_repo(dir: &Path) {
    git(dir, &["init", "-q"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    git(dir, &["config", "user.name", "Test User"]);
    git(dir, &["config", "commit.gpgsign", "false"]);
}

fn run_cs(
    dir: &Path,
    args: &[&str],
    env_extra: &[(&str, &str)],
    stdin_bytes: Option<&[u8]>,
) -> Output {
    let ws_tmp = tempfile::NamedTempFile::new().expect("temp workspace.toml");
    let mut cmd = Command::new(bin());
    cmd.current_dir(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("LIBRARIAN_WORKSPACE", ws_tmp.path());
    for (k, v) in env_extra {
        cmd.env(k, v);
    }
    if stdin_bytes.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn codescout");
    if let Some(bytes) = stdin_bytes {
        use std::io::Write;
        child.stdin.take().unwrap().write_all(bytes).unwrap();
    }
    child.wait_with_output().expect("wait codescout")
}

fn parse_json(out: &Output) -> Value {
    let s = String::from_utf8_lossy(&out.stdout);
    serde_json::from_str(&s).unwrap_or_else(|e| {
        panic!(
            "expected JSON on stdout, got error {e}:\nstdout: {s}\nstderr: {}",
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

fn keys_of(v: &Value) -> Vec<String> {
    let mut keys: Vec<String> = v
        .as_object()
        .expect("JSON object")
        .keys()
        .cloned()
        .collect();
    keys.sort();
    keys
}

#[test]
fn uninitialized_repo_json_reads_write_zero_files_and_exit_2() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let gitignore = dir.path().join(".gitignore");
    std::fs::write(&gitignore, "target/\n").unwrap();
    let before_gi = std::fs::read(&gitignore).unwrap();

    for args in [
        &["box", "--json"][..],
        &["box", "quality/bugs", "--json"][..],
        &["box", "quality/bugs", "list", "--json"][..],
        &["box", "decisions", "--json"][..],
        &["box", "timeline", "--json"][..],
    ] {
        let out = run_cs(dir.path(), args, &[], None);
        assert_eq!(
            out.status.code(),
            Some(2),
            "args={args:?} stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let v = parse_json(&out);
        assert_eq!(v["shown"], false, "args={args:?} v={v}");
        assert!(v["not_shown"].as_str().is_some(), "args={args:?} v={v}");
        assert!(
            !dir.path().join(".codescout").exists(),
            "args={args:?} created .codescout/"
        );
        assert!(
            !dir.path().join("docs/boxes").exists(),
            "args={args:?} created docs/boxes/"
        );
        assert_eq!(
            std::fs::read(&gitignore).unwrap(),
            before_gi,
            "args={args:?} modified .gitignore"
        );
    }
}

#[test]
fn builtin_rulings_template_and_enriched_decisions_timeline_json() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::write(dir.path().join(".gitignore"), "/.codescout/derived.db*\n").unwrap();
    std::fs::write(dir.path().join("README.md"), "# Repo\n").unwrap();
    git(dir.path(), &["add", ".gitignore", "README.md"]);
    git(dir.path(), &["commit", "-q", "-m", "init"]);

    // Create knowledge/mining/rulings via built-in rulings template.
    let made = run_cs(
        dir.path(),
        &[
            "box",
            "new",
            "rulings",
            "--title",
            "Mined rulings",
            "--json",
        ],
        &[],
        None,
    );
    assert_eq!(
        made.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&made.stdout),
        String::from_utf8_lossy(&made.stderr)
    );
    let mv = parse_json(&made);
    assert_eq!(mv["schema_version"], 1, "{mv}");
    assert_eq!(mv["done"], true, "{mv}");
    assert_eq!(mv["address"], "knowledge/mining/rulings", "{mv}");

    let readme = std::fs::read_to_string(
        dir.path()
            .join("docs/boxes/knowledge/mining/rulings/readme.md"),
    )
    .unwrap();
    assert!(readme.contains("commit: new-entries"), "{readme}");

    // Commit the new collection so add/close run cleanly.
    git(dir.path(), &["add", "docs/boxes"]);
    git(
        dir.path(),
        &["commit", "-q", "-m", "add rulings collection"],
    );

    // Add a ruling entry with prose body.
    let added = run_cs(
        dir.path(),
        &[
            "box",
            "--json",
            "knowledge/mining/rulings",
            "add",
            "--title",
            "Keep JSON schemas additive",
            "--text",
            "body",
            "-",
        ],
        &[],
        Some(b"Always keep additive fields on schema version 1. Breaking changes bump the version.\n"),
    );
    assert_eq!(
        added.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&added.stdout),
        String::from_utf8_lossy(&added.stderr)
    );
    let av = parse_json(&added);
    assert_eq!(av["schema_version"], 1, "{av}");
    assert_eq!(av["done"], true, "{av}");
    let entry_key = av["key"].as_str().unwrap().to_string();

    // Check decisions --json carries summary.
    let dec = run_cs(dir.path(), &["box", "decisions", "--json"], &[], None);
    assert_eq!(dec.status.code(), Some(0));
    let dv = parse_json(&dec);
    assert_eq!(dv["schema_version"], 1, "{dv}");
    let d0 = &dv["boxes"][0]["decisions"][0];
    assert_eq!(d0["key"], entry_key);
    assert_eq!(
        d0["summary"],
        "Always keep additive fields on schema version 1."
    );

    // Close the decision (dropped) and verify timeline --json still carries title and summary.
    let closed = run_cs(
        dir.path(),
        &[
            "box",
            "--json",
            "knowledge/mining/rulings",
            "close",
            &entry_key,
            "dropped",
        ],
        &[],
        None,
    );
    assert_eq!(
        closed.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&closed.stdout),
        String::from_utf8_lossy(&closed.stderr)
    );
    let tl = run_cs(dir.path(), &["box", "timeline", "--json"], &[], None);
    assert_eq!(tl.status.code(), Some(0));
    let tv = parse_json(&tl);
    assert_eq!(tv["schema_version"], 1, "{tv}");
    let items = tv["items"].as_array().unwrap();
    assert!(!items.is_empty(), "{tv}");
    for item in items {
        assert_eq!(item["title"], "Keep JSON schemas additive", "{item}");
        assert_eq!(
            item["summary"], "Always keep additive fields on schema version 1.",
            "{item}"
        );
    }
}

#[test]
fn list_show_and_gitignored_collection_now_close_json() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::write(
        dir.path().join(".gitignore"),
        "/.codescout/derived.db*\ndocs/boxes/live/sessions/\n",
    )
    .unwrap();
    git(dir.path(), &["add", ".gitignore"]);
    git(dir.path(), &["commit", "-q", "-m", "ignore live/sessions"]);

    // Create git-ignored collection live/sessions.
    let col_dir = dir.path().join("docs/boxes/live/sessions");
    std::fs::create_dir_all(&col_dir).unwrap();
    std::fs::write(
        dir.path().join("docs/boxes/live/readme.md"),
        "---\nkind: box\nstatus: active\ntitle: Live\n---\n\n# Live\n",
    )
    .unwrap();
    std::fs::write(
        col_dir.join("readme.md"),
        "---\nkind: collection\nstatus: active\ntitle: Live sessions\nlifetime: ledger\nentry_kinds: [picture]\nstatuses: {open: open, blocked: blocked, done: terminal}\ninitial_status: open\nkey_style: dated\nfields: {session: {type: scalar}}\n---\n\n# Live sessions\n",
    )
    .unwrap();

    // Add an entry to the git-ignored collection.
    let added = run_cs(
        dir.path(),
        &[
            "box",
            "--json",
            "live/sessions",
            "add",
            "--kind",
            "picture",
            "--title",
            "Picture: demo",
            r#"{"fields":{"session":"sess-42"},"body":"First summary sentence. Second sentence.\n\n## Now\n\nInitial state\n"}"#,
        ],
        &[],
        None,
    );
    assert_eq!(
        added.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&added.stdout),
        String::from_utf8_lossy(&added.stderr)
    );
    let av = parse_json(&added);
    let key = av["key"].as_str().unwrap().to_string();

    // Verify list --json and show --json carry enriched fields.
    let listed = run_cs(
        dir.path(),
        &["box", "live/sessions", "list", "--json"],
        &[],
        None,
    );
    assert_eq!(listed.status.code(), Some(0));
    let lv = parse_json(&listed);
    assert_eq!(lv["schema_version"], 1, "{lv}");
    let row = &lv["entries"][0];
    assert_eq!(row["key"], key);
    assert_eq!(row["fields"]["session"], "sess-42");
    assert_eq!(row["sessions"], serde_json::json!(["sess-42"]));
    assert_eq!(row["now"], "Initial state");
    assert_eq!(row["summary"], "First summary sentence.");
    assert!(row["bytes"].as_u64().unwrap() > 0);

    // Run `now` on the git-ignored entry.
    let updated = run_cs(
        dir.path(),
        &[
            "box",
            "--json",
            "live/sessions",
            "now",
            &key,
            "--text",
            "body",
            "-",
        ],
        &[],
        Some(b"Updated live picture\n"),
    );
    assert_eq!(
        updated.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&updated.stdout),
        String::from_utf8_lossy(&updated.stderr)
    );
    let uv = parse_json(&updated);
    assert_eq!(uv["schema_version"], 1, "{uv}");
    assert_eq!(uv["done"], true, "{uv}");

    let shown = run_cs(
        dir.path(),
        &["box", "live/sessions", "show", &key, "--json"],
        &[],
        None,
    );
    assert_eq!(shown.status.code(), Some(0));
    let sv = parse_json(&shown);
    assert_eq!(sv["schema_version"], 1, "{sv}");
    assert_eq!(sv["now"], "Updated live picture");
    assert_eq!(sv["fields"]["session"], "sess-42");
    assert_eq!(sv["sessions"], serde_json::json!(["sess-42"]));
    assert!(sv["body"]
        .as_str()
        .unwrap()
        .contains("Updated live picture"));
    assert!(sv["bytes"].as_u64().unwrap() > 0);

    // Run `close` on the git-ignored entry.
    let closed = run_cs(
        dir.path(),
        &["box", "--json", "live/sessions", "close", &key, "done"],
        &[],
        None,
    );
    assert_eq!(
        closed.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&closed.stdout),
        String::from_utf8_lossy(&closed.stderr)
    );
    let shown_after = run_cs(
        dir.path(),
        &["box", "live/sessions", "show", &key, "--json"],
        &[],
        None,
    );
    assert_eq!(shown_after.status.code(), Some(0));
    let sv2 = parse_json(&shown_after);
    assert_eq!(sv2["status"], "done", "{sv2}");
}

#[test]
fn symbols_json_works_offline_with_empty_path_and_pinned_schema() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("demo.rs");
    std::fs::write(
        &file,
        "pub struct Widget { pub id: u32 }\n\npub fn build_widget() -> Widget { Widget { id: 1 } }\n",
    )
    .unwrap();

    let out = Command::new(bin())
        .args(["symbols", "--json", file.to_str().unwrap()])
        .env("PATH", "")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("spawn codescout symbols");
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let v = parse_json(&out);
    assert_eq!(v["schema_version"], 1, "{v}");
    assert_eq!(
        keys_of(&v),
        ["file", "schema_version", "symbols", "truncated"]
    );
    assert_eq!(v["truncated"], false);
    let syms = v["symbols"].as_array().unwrap();
    assert!(syms.len() >= 2, "{v}");
    for s in syms {
        assert_eq!(keys_of(s), ["end_line", "kind", "line", "name"]);
    }
    let names: Vec<&str> = syms.iter().filter_map(|s| s["name"].as_str()).collect();
    assert!(names.contains(&"Widget"), "{names:?}");
    assert!(names.contains(&"build_widget"), "{names:?}");
}

#[test]
fn box_umbrella_json_handles_main_checkout_worktree_and_outside_repo() {
    let base = tempfile::tempdir().unwrap();
    let member_a = base.path().join("member-a");
    let member_b = base.path().join("member-b");
    let wt_a = base.path().join("wt-a");
    let outside = base.path().join("outside");
    for d in [&member_a, &member_b, &outside] {
        std::fs::create_dir_all(d).unwrap();
        init_repo(d);
        std::fs::write(d.join("README.md"), "# repo\n").unwrap();
        git(d, &["add", "README.md"]);
        git(d, &["commit", "-q", "-m", "init"]);
    }
    git(
        &member_a,
        &["worktree", "add", "-b", "wt-branch", wt_a.to_str().unwrap()],
    );

    let ws_file = base.path().join("workspace.toml");
    let a_canon = std::fs::canonicalize(&member_a).unwrap();
    let b_canon = std::fs::canonicalize(&member_b).unwrap();
    let wt_canon = std::fs::canonicalize(&wt_a).unwrap();
    let out_canon = std::fs::canonicalize(&outside).unwrap();
    std::fs::write(
        &ws_file,
        format!(
            "[[umbrella]]\nname = \"suite\"\nmembers = [\"{}\", \"{}\"]\n",
            a_canon.display(),
            b_canon.display()
        ),
    )
    .unwrap();
    let ws_env = [("LIBRARIAN_WORKSPACE", ws_file.to_str().unwrap())];

    // Main checkout inside umbrella.
    let r1 = run_cs(&member_a, &["box", "umbrella", "--json"], &ws_env, None);
    assert_eq!(r1.status.code(), Some(0));
    let v1 = parse_json(&r1);
    assert_eq!(v1["schema_version"], 1, "{v1}");
    assert_eq!(
        keys_of(&v1),
        ["main_checkout", "repo", "schema_version", "umbrella"]
    );
    assert_eq!(v1["repo"], a_canon.to_str().unwrap());
    assert_eq!(v1["main_checkout"], a_canon.to_str().unwrap());
    assert_eq!(v1["umbrella"]["name"], "suite");
    assert_eq!(v1["umbrella"]["members"].as_array().unwrap().len(), 2);
    assert!(!member_a.join(".codescout").exists());

    // Linked worktree resolves main_checkout to member_a and matches umbrella.
    let r2 = run_cs(&wt_a, &["box", "umbrella", "--json"], &ws_env, None);
    assert_eq!(r2.status.code(), Some(0));
    let v2 = parse_json(&r2);
    assert_eq!(v2["schema_version"], 1, "{v2}");
    assert_eq!(v2["repo"], wt_canon.to_str().unwrap());
    assert_eq!(v2["main_checkout"], a_canon.to_str().unwrap());
    assert_eq!(v2["umbrella"]["name"], "suite");

    // Outside repo returns umbrella: null and creates no files.
    let r3 = run_cs(&outside, &["box", "umbrella", "--json"], &ws_env, None);
    assert_eq!(r3.status.code(), Some(0));
    let v3 = parse_json(&r3);
    assert_eq!(v3["schema_version"], 1, "{v3}");
    assert_eq!(v3["repo"], out_canon.to_str().unwrap());
    assert_eq!(v3["main_checkout"], out_canon.to_str().unwrap());
    assert!(v3["umbrella"].is_null(), "{v3}");
    assert!(!outside.join(".codescout").exists());
}

#[test]
fn gitignored_collection_list_all_reopen_and_edit_frontmatter_json() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::write(
        dir.path().join(".gitignore"),
        "/.codescout/derived.db*\ndocs/boxes/live/sessions/\n",
    )
    .unwrap();
    git(dir.path(), &["add", ".gitignore"]);
    git(dir.path(), &["commit", "-q", "-m", "ignore live/sessions"]);

    let col_dir = dir.path().join("docs/boxes/live/sessions");
    std::fs::create_dir_all(&col_dir).unwrap();
    std::fs::write(
        dir.path().join("docs/boxes/live/readme.md"),
        "---\nkind: box\nstatus: active\ntitle: Live\n---\n\n# Live\n",
    )
    .unwrap();
    std::fs::write(
        col_dir.join("readme.md"),
        "---\nkind: collection\nstatus: active\ntitle: Live sessions\nlifetime: ledger\nentry_kinds: [picture]\nstatuses: {open: open, blocked: blocked, done: terminal}\ninitial_status: open\nkey_style: dated\nfields: {session: {type: scalar}}\n---\n\n# Live sessions\n",
    )
    .unwrap();

    // 1. Add entry.
    let added = run_cs(
        dir.path(),
        &[
            "box",
            "--json",
            "live/sessions",
            "add",
            "--kind",
            "picture",
            "--title",
            "Picture: demo",
            r#"{"fields":{"session":"sess-1"},"body":"Summary line.\n\n## Now\n\nInitial\n"}"#,
        ],
        &[],
        None,
    );
    assert_eq!(
        added.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&added.stdout),
        String::from_utf8_lossy(&added.stderr)
    );
    let av = parse_json(&added);
    let key = av["key"].as_str().unwrap().to_string();
    let entry_path = dir.path().join(av["path"].as_str().unwrap());

    // 2. Update `now`.
    let now1 = run_cs(
        dir.path(),
        &[
            "box",
            "--json",
            "live/sessions",
            "now",
            &key,
            "--text",
            "body",
            "-",
        ],
        &[],
        Some(b"Before close\n"),
    );
    assert_eq!(
        now1.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&now1.stdout),
        String::from_utf8_lossy(&now1.stderr)
    );

    // 3. Close entry (with CODESCOUT_SESSION_ID to verify actor attribution matches doc(update)).
    let actor_env = [("CODESCOUT_SESSION_ID", "test-session")];
    let closed = run_cs(
        dir.path(),
        &["box", "--json", "live/sessions", "close", &key, "done"],
        &actor_env,
        None,
    );
    assert_eq!(
        closed.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&closed.stdout),
        String::from_utf8_lossy(&closed.stderr)
    );
    let closed_text = std::fs::read_to_string(&entry_path).unwrap();
    assert!(closed_text.contains("status: done"), "{closed_text}");
    assert!(closed_text.contains("closed:"), "{closed_text}");
    assert!(
        closed_text.contains("open -> done codescout:test-session"),
        "{closed_text}"
    );

    // 4. `list --json` hides closed entry; `list --all --json` returns it.
    let live_list = run_cs(
        dir.path(),
        &["box", "live/sessions", "list", "--json"],
        &[],
        None,
    );
    assert_eq!(live_list.status.code(), Some(0));
    let llv = parse_json(&live_list);
    assert_eq!(llv["schema_version"], 1, "{llv}");
    assert!(llv["entries"].as_array().unwrap().is_empty(), "{llv}");
    assert_eq!(llv["hidden"]["terminal"], 1, "{llv}");

    let all_list = run_cs(
        dir.path(),
        &["box", "live/sessions", "list", "--all", "--json"],
        &[],
        None,
    );
    assert_eq!(all_list.status.code(), Some(0));
    let alv = parse_json(&all_list);
    assert_eq!(alv["schema_version"], 1, "{alv}");
    assert_eq!(alv["shown"], true, "{alv}");
    assert_eq!(alv["hidden"]["terminal"], 0, "{alv}");
    let rows = alv["entries"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{alv}");
    assert_eq!(rows[0]["key"], key, "{alv}");
    assert_eq!(rows[0]["status"], "done", "{alv}");
    assert_eq!(rows[0]["archived"], false, "{alv}");
    assert_eq!(rows[0]["fields"]["session"], "sess-1", "{alv}");

    // 5. Invalid status on git-ignored entry is refused (exit 2, writes nothing).
    let before_invalid = std::fs::read_to_string(&entry_path).unwrap();
    let bad = run_cs(
        dir.path(),
        &[
            "box",
            "--json",
            "live/sessions",
            "edit",
            &key,
            "--status",
            "bogus",
        ],
        &[],
        None,
    );
    assert_eq!(
        bad.status.code(),
        Some(2),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&bad.stdout),
        String::from_utf8_lossy(&bad.stderr)
    );
    let bv = parse_json(&bad);
    assert_eq!(bv["done"], false, "{bv}");
    assert!(bv["not_done"].as_str().unwrap().contains("bogus"), "{bv}");
    assert_eq!(
        std::fs::read_to_string(&entry_path).unwrap(),
        before_invalid,
        "refused edit must write nothing"
    );

    // Terminal status passed to `edit --status` is also refused (exit 2, writes nothing).
    let bad_term = run_cs(
        dir.path(),
        &[
            "box",
            "--json",
            "live/sessions",
            "edit",
            &key,
            "--status",
            "done",
        ],
        &[],
        None,
    );
    assert_eq!(bad_term.status.code(), Some(2));
    assert_eq!(
        std::fs::read_to_string(&entry_path).unwrap(),
        before_invalid,
        "refused terminal edit must write nothing"
    );

    // Moving to a `blocked` status without `revisit_by` is refused (exit 2, writes nothing).
    let bad_blocked = run_cs(
        dir.path(),
        &[
            "box",
            "--json",
            "live/sessions",
            "edit",
            &key,
            "--status",
            "blocked",
        ],
        &actor_env,
        None,
    );
    assert_eq!(
        bad_blocked.status.code(),
        Some(2),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&bad_blocked.stdout),
        String::from_utf8_lossy(&bad_blocked.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(&entry_path).unwrap(),
        before_invalid,
        "refused blocked edit without revisit_by must write nothing"
    );

    // Moving to `blocked` WITH `revisit_by` succeeds and sets `revisit_by`.
    let blocked = run_cs(
        dir.path(),
        &[
            "box",
            "--json",
            "live/sessions",
            "edit",
            &key,
            "--status",
            "blocked",
            r#"{"fields":{"revisit_by":"2099-01-01"}}"#,
        ],
        &actor_env,
        None,
    );
    assert_eq!(
        blocked.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&blocked.stdout),
        String::from_utf8_lossy(&blocked.stderr)
    );
    let blocked_text = std::fs::read_to_string(&entry_path).unwrap();
    assert!(blocked_text.contains("status: blocked"), "{blocked_text}");
    assert!(
        blocked_text.contains("revisit_by: 2099-01-01"),
        "{blocked_text}"
    );
    assert!(
        !blocked_text.contains("\nclosed:"),
        "reopening into blocked must remove closed date: {blocked_text}"
    );

    // Re-close so step 6 directly tests reopening from a terminal status into `open`.
    let reclosed = run_cs(
        dir.path(),
        &["box", "--json", "live/sessions", "close", &key, "done"],
        &actor_env,
        None,
    );
    assert_eq!(reclosed.status.code(), Some(0));

    // 6. Reopen with `edit <key> --status open --json`.
    let reopened = run_cs(
        dir.path(),
        &[
            "box",
            "--json",
            "live/sessions",
            "edit",
            &key,
            "--status",
            "open",
        ],
        &actor_env,
        None,
    );
    assert_eq!(
        reopened.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&reopened.stdout),
        String::from_utf8_lossy(&reopened.stderr)
    );
    let rv = parse_json(&reopened);
    assert_eq!(rv["schema_version"], 1, "{rv}");
    assert_eq!(rv["done"], true, "{rv}");
    assert_eq!(rv["box"], "live/sessions", "{rv}");
    assert_eq!(rv["key"], key, "{rv}");
    assert_eq!(rv["status"], "open", "{rv}");

    let reopened_text = std::fs::read_to_string(&entry_path).unwrap();
    assert!(reopened_text.contains("status: open"), "{reopened_text}");
    assert!(
        !reopened_text.contains("\nclosed:"),
        "reopening must remove closed date: {reopened_text}"
    );
    assert!(
        !reopened_text.contains("\nrevisit_by:"),
        "reopening into open must clear revisit_by: {reopened_text}"
    );
    assert!(reopened_text.contains("status_since:"), "{reopened_text}");
    assert!(
        reopened_text.contains("open -> done codescout:test-session"),
        "{reopened_text}"
    );
    assert!(
        reopened_text.contains("done -> open codescout:test-session"),
        "{reopened_text}"
    );

    // 7. Reopened entry appears in live `list --json` and accepts `now` + title/fields edits.
    let live_after = run_cs(
        dir.path(),
        &["box", "live/sessions", "list", "--json"],
        &[],
        None,
    );
    assert_eq!(live_after.status.code(), Some(0));
    let lav = parse_json(&live_after);
    assert_eq!(lav["entries"].as_array().unwrap().len(), 1, "{lav}");
    assert_eq!(lav["entries"][0]["status"], "open", "{lav}");

    let now2 = run_cs(
        dir.path(),
        &[
            "box",
            "--json",
            "live/sessions",
            "now",
            &key,
            "--text",
            "body",
            "-",
        ],
        &[],
        Some(b"Reopened live state\n"),
    );
    assert_eq!(
        now2.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&now2.stdout),
        String::from_utf8_lossy(&now2.stderr)
    );
    let n2v = parse_json(&now2);
    assert_eq!(n2v["schema_version"], 1, "{n2v}");
    assert_eq!(n2v["done"], true, "{n2v}");

    let field_edit = run_cs(
        dir.path(),
        &[
            "box",
            "--json",
            "live/sessions",
            "edit",
            &key,
            "--title",
            "Picture: demo v2",
            r#"{"fields":{"session":"sess-2"}}"#,
        ],
        &[],
        None,
    );
    assert_eq!(
        field_edit.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&field_edit.stdout),
        String::from_utf8_lossy(&field_edit.stderr)
    );
    let fev = parse_json(&field_edit);
    assert_eq!(fev["schema_version"], 1, "{fev}");
    assert_eq!(fev["done"], true, "{fev}");

    // Undeclared field on git-ignored entry is refused (exit 2, writes nothing).
    let before_undeclared = std::fs::read_to_string(&entry_path).unwrap();
    let bad_field = run_cs(
        dir.path(),
        &[
            "box",
            "--json",
            "live/sessions",
            "edit",
            &key,
            r#"{"fields":{"undeclared":"x"}}"#,
        ],
        &actor_env,
        None,
    );
    assert_eq!(bad_field.status.code(), Some(2));
    assert_eq!(
        std::fs::read_to_string(&entry_path).unwrap(),
        before_undeclared,
        "refused undeclared field must write nothing"
    );

    // Tags (`--tag` / `--untag`) and body `--old`/`--new` edits work on git-ignored entries.
    let tagged = run_cs(
        dir.path(),
        &[
            "box",
            "--json",
            "live/sessions",
            "edit",
            &key,
            "--tag",
            "active",
            "--tag",
            "urgent",
        ],
        &actor_env,
        None,
    );
    assert_eq!(tagged.status.code(), Some(0));

    let untagged = run_cs(
        dir.path(),
        &[
            "box",
            "--json",
            "live/sessions",
            "edit",
            &key,
            "--untag",
            "urgent",
            r#"{"fields":{"session":null}}"#,
        ],
        &actor_env,
        None,
    );
    assert_eq!(untagged.status.code(), Some(0));

    let body_edit = run_cs(
        dir.path(),
        &[
            "box",
            "--json",
            "live/sessions",
            "edit",
            &key,
            "--old",
            "Reopened live state",
            "--new",
            "Edited body state",
        ],
        &actor_env,
        None,
    );
    assert_eq!(body_edit.status.code(), Some(0));

    let shown = run_cs(
        dir.path(),
        &["box", "live/sessions", "show", &key, "--json"],
        &[],
        None,
    );
    assert_eq!(shown.status.code(), Some(0));
    let sv = parse_json(&shown);
    assert_eq!(sv["status"], "open", "{sv}");
    assert_eq!(sv["title"], "Picture: demo v2", "{sv}");
    assert!(sv["fields"].get("session").is_none(), "{sv}");
    assert_eq!(sv["now"], "Edited body state", "{sv}");

    let final_list = run_cs(
        dir.path(),
        &["box", "live/sessions", "list", "--json"],
        &[],
        None,
    );
    assert_eq!(final_list.status.code(), Some(0));
    let flv = parse_json(&final_list);
    assert_eq!(
        flv["entries"][0]["tags"],
        serde_json::json!(["active"]),
        "{flv}"
    );
}

#[test]
fn start_locked_project_refuses_startup_without_project_flag() {
    let dir = tempfile::tempdir().unwrap();
    let out = run_cs(dir.path(), &["start", "--locked-project"], &[], None);
    assert!(!out.status.success(), "expected non-zero exit");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("--locked-project requires -p"),
        "unexpected stderr: {stderr}"
    );
}
