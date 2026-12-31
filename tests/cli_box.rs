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

/// `codescout box <args>` in the fixture project, outside any Claude Code session.
fn boxed(fx: &Fixture, args: &[&str]) -> Output {
    boxed_in(fx, None, args)
}

/// `codescout box <args>` in the fixture project, in the Claude Code session `session` (`None`:
/// none). The session's ledgers go under the fixture's state directory.
fn boxed_in(fx: &Fixture, session: Option<&str>, args: &[&str]) -> Output {
    boxed_at(fx, &fx.root, session, args)
}
/// The command `codescout box <args>` in `dir`, in the Claude Code session `session` (`None`: none),
/// ready to run or to spawn. State goes to the fixture's scratch directory.
fn box_command(
    fx: &Fixture,
    dir: &std::path::Path,
    session: Option<&str>,
    args: &[&str],
) -> Command {
    box_command_with(fx, dir, session, args, &[])
}

/// [`box_command`] with the environment variables `extra` set last, so they win over the fixture's.
fn box_command_with(
    fx: &Fixture,
    dir: &std::path::Path,
    session: Option<&str>,
    args: &[&str],
    extra: &[(&str, &std::path::Path)],
) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_codescout"));
    cmd.arg("box")
        .args(args)
        .current_dir(dir)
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
        .env_remove("CODESCOUT_EMBEDDING_URL")
        .env_remove("CODESCOUT_EMBEDDER_URL")
        .env_remove("CODESCOUT_EMBED_URL")
        .env_remove("CODESCOUT_EMBEDDING_MODEL")
        .env_remove("CODESCOUT_EMBEDDER_MODEL")
        .env_remove("CODESCOUT_EMBED_MODEL")
        .env_remove("CODEX_SESSION_ID")
        .env_remove("CODEX_THREAD_ID")
        .env_remove("ANTIGRAVITY_AGENT")
        .env_remove("ANTIGRAVITY_CONVERSATION_ID")
        .env_remove("ANTIGRAVITY_SOURCE_METADATA");
    for (name, value) in extra {
        cmd.env(name, value);
    }
    match session {
        Some(id) => cmd.env("CLAUDE_CODE_SESSION_ID", id),
        None => cmd.env_remove("CLAUDE_CODE_SESSION_ID"),
    };
    cmd
}

/// `codescout box <args>` run in `dir` (a folder of the fixture project), in the session `session`.
fn boxed_at(fx: &Fixture, dir: &std::path::Path, session: Option<&str>, args: &[&str]) -> Output {
    boxed_at_with(fx, dir, session, args, &[])
}

/// [`boxed_at`] with the environment variables `extra` set last, so they win over the fixture's.
fn boxed_at_with(
    fx: &Fixture,
    dir: &std::path::Path,
    session: Option<&str>,
    args: &[&str],
    extra: &[(&str, &std::path::Path)],
) -> Output {
    box_command_with(fx, dir, session, args, extra)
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
    // A `doc` write needs an opted-in checkout (E7c-1).
    opt_in(&fx);
    with_skeleton(&fx);
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "first"]);
    std::fs::write(fx.root.join("dirty.txt"), "x").unwrap();
    let head = git(&fx.root, &["rev-parse", "--short", "HEAD"]);

    let out = boxed(&fx, &[]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("branch: trunk;"), "{stdout}");
    assert!(stdout.contains(&format!("head: {head};")), "{stdout}");
    assert!(stdout.contains("dirty paths: 1;"), "{stdout}");
}

#[test]
fn a_collection_box_opens_through_the_binary() {
    let fx = fixture();
    let dir = fx.root.join("docs/boxes/l/l");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("readme.md"),
        "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n---\nBody.\n",
    )
    .unwrap();
    let scripts = fx.root.join("docs/boxes/l/l/scripts");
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

#[test]
fn list_and_find_filter_on_a_tag_through_the_binary() {
    let fx = fixture();
    let dir = fx.root.join("docs/boxes/l/l");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("readme.md"),
        "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n---\nBody.\n",
    )
    .unwrap();
    for (name, tags) in [("2026-11-10-one", "[system]"), ("2026-11-09-two", "[]")] {
        std::fs::write(
            dir.join(format!("{name}.md")),
            format!("---\nentry_kind: f\ntitle: Entry {name}\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-11-10\ntags: {tags}\n---\n"),
        )
        .unwrap();
    }
    let out = boxed(&fx, &["l", "list", "--tag", "system"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(
        stdout.starts_with("2026-11-10-one  open  Entry 2026-11-10-one\n"),
        "{stdout}"
    );
    assert!(!stdout.contains("two"), "{stdout}");
    let out = boxed(&fx, &["l", "find", "entry", "--tag", "system"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(
        stdout.contains("1 of 1 live entries of l hold \"entry\" (title and body; tag system;"),
        "{stdout}"
    );
}

#[test]
fn list_orders_by_a_status_since_term_newest_first() {
    let fx = fixture();
    let dir = fx.root.join("docs/boxes/l/l");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("readme.md"),
        "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\nrank: [-status_since]\n---\nBody.\n",
    )
    .unwrap();
    // `created` runs against `status_since`, so the default newest-created order differs.
    for (name, created, since) in [
        ("2026-11-10-a", "2026-11-10", "2026-11-01"),
        ("2026-11-09-b", "2026-11-09", "2026-11-12"),
        ("2026-11-08-c", "2026-11-08", "2026-11-05"),
    ] {
        std::fs::write(
            dir.join(format!("{name}.md")),
            format!("---\nentry_kind: f\ntitle: T{name}\nstatus: open\nstatus_since: {since}\ncreated: {created}\n---\n"),
        )
        .unwrap();
    }
    let out = boxed(&fx, &["l", "list"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    let pos = |k: &str| {
        stdout
            .find(k)
            .unwrap_or_else(|| panic!("{k} missing: {stdout}"))
    };
    assert!(
        pos("2026-11-09-b") < pos("2026-11-08-c") && pos("2026-11-08-c") < pos("2026-11-10-a"),
        "{stdout}"
    );
}

// ---- running a verb ---------------------------------------------------------------------------

const LEDGER: &str = "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, waiting: blocked, fixed: terminal}\ninitial_status: open\n---\nBody.\n";

/// The ledger `l` with the verb `name`, in a real git repository with everything committed.
fn box_with_verb(fx: &Fixture, name: &str, text: &str) {
    box_with_verb_in(fx, LEDGER, name, text);
}

/// [`box_with_verb`] over the readme text `readme` of the ledger `l`.
fn box_with_verb_in(fx: &Fixture, readme: &str, name: &str, text: &str) {
    std::fs::remove_dir_all(fx.root.join(".git")).unwrap();
    git(&fx.root, &["init", "-q", "-b", "trunk"]);
    let dir = fx.root.join("docs/boxes/l/l");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("readme.md"), readme).unwrap();
    let scripts = fx.root.join("docs/boxes/l/l/scripts");
    std::fs::create_dir_all(&scripts).unwrap();
    std::fs::write(scripts.join(format!("{name}.py")), text).unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "first"]);
}

/// `codescout box <args>` with `input` on stdin.
fn boxed_stdin(fx: &Fixture, args: &[&str], input: &str) -> Output {
    use std::io::Write;
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_codescout"));
    cmd.arg("box")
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
        .env_remove("CODESCOUT_SESSION_ID")
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .env_remove("ANTIGRAVITY_AGENT")
        .env_remove("ANTIGRAVITY_CONVERSATION_ID")
        .env_remove("ANTIGRAVITY_SOURCE_METADATA")
        .env_remove("CODEX_SESSION_ID")
        .env_remove("CODEX_THREAD_ID")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn text(out: &[u8]) -> String {
    String::from_utf8_lossy(out).into_owned()
}

#[test]
fn the_verb_exit_code_passes_through() {
    let fx = fixture();
    box_with_verb(&fx, "boom", "raise SystemExit(7)\n");
    let out = boxed(&fx, &["l", "boom"]);
    assert_eq!(out.status.code(), Some(7), "{}", text(&out.stderr));
}

#[test]
fn arguments_and_stdin_reach_the_verb() {
    let fx = fixture();
    box_with_verb(
        &fx,
        "echo",
        "import sys\nprint(sys.argv[1:])\nprint(sys.stdin.read())\n",
    );
    let out = boxed_stdin(
        &fx,
        &["l", "echo", "--flag", "two words", "-x"],
        "from stdin",
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "['--flag', 'two words', '-x']\nfrom stdin\n"
    );
}

// mutation: let the binary or the runner take `--text` for itself, or drop it before the verb.
#[test]
fn text_reaches_a_verb_that_reads_its_input_through_the_helper() {
    let fx = fixture();
    box_with_verb(
        &fx,
        "take",
        "import json\nimport codescout\n\
         data, rest = codescout.read_input()\n\
         print(json.dumps(data))\nprint(rest)\n",
    );
    let body = "a `tick`, $HOME, C:\\temp\\new, \"q\", 'a'\n\ttabbed\n";
    let out = boxed_stdin(
        &fx,
        &["l", "take", r#"{"entry_kind":"f"}"#, "--text", "body", "-"],
        body,
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let stdout = text(&out.stdout);
    let mut lines = stdout.lines();
    let data: serde_json::Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    assert_eq!(data["entry_kind"], "f", "{stdout}");
    assert_eq!(
        data["body"], body,
        "the body reached the verb raw: {stdout}"
    );
    assert_eq!(
        lines.next(),
        Some("[]"),
        "no argument is left over: {stdout}"
    );
}

#[test]
fn the_verb_sees_its_box() {
    let fx = fixture();
    box_with_verb(
        &fx,
        "who",
        "import os\nfrom codescout import box\n\
         print(box.key(), box.dir(), box.state_dir() == os.environ['CODESCOUT_BOX_STATE'])\n\
         print(os.environ['CODESCOUT_BOX_STATE'])\n\
         print(os.path.isfile(os.path.join(box.state_dir(), '.gitignore')))\n\
         print(os.path.isabs(os.environ['CODESCOUT_BOX_CREATED']))\n",
    );
    let out = boxed(&fx, &["l", "who"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines[0], "l/l docs/boxes/l/l True", "{stdout}");
    assert!(
        lines[1].ends_with("/proj/.codescout/box/state/l/l") && lines[1].starts_with('/'),
        "{stdout}"
    );
    assert_eq!(lines[2], "True");
    assert_eq!(lines[3], "True");
}

// mutation: look a verb up in `.codescout/box/scripts/<box>/<collection>/`, or list a file of the
// `__pycache__` folder below `scripts/` as a verb, or report that folder as a missing box.
#[test]
fn a_verb_in_the_scripts_folder_of_its_collection_runs_and_pycache_is_no_verb() {
    let fx = fixture();
    std::fs::remove_dir_all(fx.root.join(".git")).unwrap();
    git(&fx.root, &["init", "-q", "-b", "trunk"]);
    let dir = fx.root.join("docs/boxes/l/l");
    std::fs::create_dir_all(dir.join("scripts/__pycache__")).unwrap();
    std::fs::write(dir.join("readme.md"), LEDGER).unwrap();
    std::fs::write(
        dir.join("scripts/hello.py"),
        "\"\"\"Say hello.\"\"\"\nimport os\nprint(os.environ['CODESCOUT_BOX_KEY'])\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("scripts/__pycache__/hello.cpython-314.pyc"),
        b"\0\0",
    )
    .unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "first"]);
    let out = boxed(&fx, &["l/l", "hello"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "l/l\n");
    let out = boxed(&fx, &["l/l"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert_eq!(
        shown.lines().filter(|l| l.starts_with("- hello")).count(),
        1,
        "{shown}"
    );
    assert!(shown.contains("- hello: Say hello.\n"), "{shown}");
    let out = boxed(&fx, &[]);
    let root = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{root}");
    assert!(!root.contains("box missing"), "{root}");
}

// ---- a collection at an address ------------------------------------------------------------------

const BUGS: &str = "---\ntitle: Bugs\nlifetime: ledger\nentry_kinds: [bug]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n---\nBody.\n";

/// The collection `address` (`<box>/<collection>`) with `readme`, and the readme of its box when the
/// box has none yet.
fn collection_at(fx: &Fixture, address: &str, readme: &str) {
    let (box_key, _) = address.split_once('/').unwrap();
    let box_readme = fx.root.join(format!("docs/boxes/{box_key}/readme.md"));
    if !box_readme.exists() {
        std::fs::create_dir_all(box_readme.parent().unwrap()).unwrap();
        std::fs::write(
            &box_readme,
            format!("---\nkind: box\ntitle: {box_key}\n---\n"),
        )
        .unwrap();
    }
    let dir = fx.root.join(format!("docs/boxes/{address}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("readme.md"), readme).unwrap();
}

/// The verb `name` of the collection `address`, at `docs/boxes/<box>/<collection>/scripts/`.
fn verb_at(fx: &Fixture, address: &str, name: &str, text: &str) {
    let dir = fx.root.join(format!("docs/boxes/{address}/scripts"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{name}.py")), text).unwrap();
}

/// The files below `docs/boxes/<address>/` other than its readme and its `scripts/` folder,
/// repo-relative.
fn entry_files(fx: &Fixture, address: &str) -> Vec<String> {
    let scripts = fx.root.join(format!("docs/boxes/{address}/scripts"));
    entries_under(&fx.root.join(format!("docs/boxes/{address}")))
        .into_iter()
        .filter(|p| p.is_file() && p.file_name().is_some_and(|n| n != "readme.md"))
        .filter(|p| !p.starts_with(&scripts))
        .map(|p| {
            p.strip_prefix(&fx.root)
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

// mutation: give the verb the key as typed (`bugs`) in `CODESCOUT_BOX_KEY`, or look its script up
// in `docs/boxes/<collection>/scripts/`.
#[test]
fn a_verb_runs_with_the_address_as_its_key() {
    let fx = fixture();
    identity_repo(&fx);
    collection_at(&fx, "quality/bugs", BUGS);
    verb_at(
        &fx,
        "quality/bugs",
        "echo",
        "import codescout\nb = codescout.box\nprint(b.key(), b.box(), b.collection())\n",
    );
    commit_all(&fx);
    for target in ["quality/bugs", "bugs"] {
        let out = boxed(&fx, &[target, "echo"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{target}: {}{}",
            text(&out.stdout),
            text(&out.stderr)
        );
        assert_eq!(text(&out.stdout), "quality/bugs quality bugs\n", "{target}");
    }
    assert!(fx
        .root
        .join(".codescout/box/state/quality/bugs/.gitignore")
        .is_file());
}

// ---- a verb of a whole box ---------------------------------------------------------------------

/// The verb `name` of the box `box_key`, at `docs/boxes/<box>/scripts/`.
fn box_verb_at(fx: &Fixture, box_key: &str, name: &str, text: &str) {
    let dir = fx.root.join(format!("docs/boxes/{box_key}/scripts"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{name}.py")), text).unwrap();
}

/// A ledger readme of the one kind `kind`, with `extra` frontmatter lines (`commit: …`).
fn ledger_of(kind: &str, extra: &str) -> String {
    format!(
        "---\ntitle: {kind}\nlifetime: ledger\nentry_kinds: [{kind}]\nstatuses: {{open: open, fixed: terminal}}\ninitial_status: open\n{extra}---\nBody.\n"
    )
}

// mutation: give a box verb the variables of a collection, look its script up in a collection's
// `scripts/`, or leave `box_verbs` out of the box view.
#[test]
fn a_box_verb_runs_at_the_box_key_with_the_box_variables() {
    let fx = fixture();
    identity_repo(&fx);
    collection_at(&fx, "eval/cases", &ledger_of("case", ""));
    collection_at(&fx, "eval/stats", &ledger_of("stat", ""));
    box_verb_at(
        &fx,
        "eval",
        "score",
        "\"\"\"Score the cases.\n\nThe rest of the docstring.\n\"\"\"\nimport os\n\
         print(os.environ['CODESCOUT_BOX_KEY'])\n\
         print(os.environ['CODESCOUT_BOX_DIR'])\n\
         print(os.environ['CODESCOUT_BOX_STATE'])\n\
         print(os.path.isabs(os.environ['CODESCOUT_BOX_CREATED']))\n",
    );
    let tests = fx.root.join("docs/boxes/eval/scripts/tests");
    std::fs::create_dir_all(&tests).unwrap();
    std::fs::write(tests.join("test_score.py"), "def test_score():\n    pass\n").unwrap();
    commit_all(&fx);

    let out = boxed(&fx, &["eval", "score"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines[..2], ["eval", "docs/boxes/eval"], "{stdout}");
    assert!(
        lines[2].starts_with('/') && lines[2].ends_with("/proj/.codescout/box/state/eval/.box"),
        "{stdout}"
    );
    assert_eq!(lines[3], "True", "{stdout}");
    assert!(fx
        .root
        .join(".codescout/box/state/eval/.box/.gitignore")
        .is_file());
    assert_eq!(git(&fx.root, &["status", "--porcelain"]), "");

    let out = boxed(&fx, &["eval"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(
        shown.contains("box verbs:\n- score: Score the cases.\n"),
        "{shown}"
    );
    let v: serde_json::Value =
        serde_json::from_str(&text(&boxed(&fx, &["eval", "--json"]).stdout)).unwrap();
    assert_eq!(
        v["box_verbs"],
        serde_json::json!([{"name": "score", "description": "Score the cases."}]),
        "{v}"
    );
    // The state folder of the box is no box of its own.
    let root = text(&boxed(&fx, &[]).stdout);
    assert!(!root.contains("box missing"), "{root}");
}

// mutation: ask `aim` before the box verbs (a box of one collection then runs the collection verb),
// or leave the hidden verb out of `check`.
#[test]
fn at_a_box_key_the_box_verb_comes_first_and_check_names_the_hidden_collection_verb() {
    let fx = fixture();
    identity_repo(&fx);
    collection_at(&fx, "one/c", &ledger_of("f", ""));
    box_verb_at(&fx, "one", "x", "\"\"\"The box x.\"\"\"\nprint('box')\n");
    verb_at(&fx, "one/c", "x", "print('collection')\n");
    commit_all(&fx);

    let out = boxed(&fx, &["one", "x"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "box\n");
    let out = boxed(&fx, &["one/c", "x"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "collection\n");

    let out = boxed(&fx, &["one/c", "check"]);
    let report = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{report}");
    assert!(
        report.contains(
            "hidden by a box verb (1):\n- x: the box verb runs at codescout box one x; this one runs at codescout box one/c x\n"
        ),
        "{report}"
    );
    // The collection view of a box of one collection lists the box verbs too.
    let shown = text(&boxed(&fx, &["one"]).stdout);
    assert!(shown.contains("box verbs:\n- x: The box x.\n"), "{shown}");
}

// mutation: refuse a verb at a box key when the box has no verb of that name.
#[test]
fn a_collection_verb_at_a_box_key_still_runs_when_the_box_has_no_verb_of_that_name() {
    let fx = fixture();
    identity_repo(&fx);
    collection_at(&fx, "q/a", &ledger_of("f", ""));
    collection_at(&fx, "q/b", &ledger_of("g", ""));
    box_verb_at(&fx, "q", "other", "print('box')\n");
    verb_at(
        &fx,
        "q/b",
        "note",
        "import os\nprint(os.environ['CODESCOUT_BOX_KEY'])\n",
    );
    commit_all(&fx);
    let out = boxed(&fx, &["q", "note"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).starts_with("q/b\n"),
        "{}",
        text(&out.stdout)
    );
}

// mutation: commit every created path in one collection's folder, or by the mode of the first
// collection, or accept a path outside the box.
#[test]
fn a_box_verb_commits_each_entry_by_the_mode_of_its_collection_and_refuses_a_path_outside() {
    let fx = fixture();
    opt_in(&fx);
    identity_repo(&fx);
    collection_at(
        &fx,
        "eval/cases",
        &ledger_of("case", "commit: new-entries\n"),
    );
    collection_at(&fx, "eval/stats", &ledger_of("stat", "commit: batched\n"));
    box_verb_at(
        &fx,
        "eval",
        "score",
        "import codescout\n\
         codescout.doc.create(collection='eval/cases', kind='case', title='Alpha')\n\
         codescout.doc.create(collection='eval/stats', kind='stat', title='Beta')\n",
    );
    box_verb_at(
        &fx,
        "eval",
        "stray",
        "import os\n\
         os.makedirs('docs/other', exist_ok=True)\n\
         open('docs/other/x.md', 'w').write('x')\n\
         open(os.environ['CODESCOUT_BOX_CREATED'], 'a').write('docs/other/x.md\\n')\n",
    );
    commit_all(&fx);
    let head = git(&fx.root, &["rev-parse", "HEAD"]);

    let out = boxed_in(&fx, Some("s-eval"), &["eval", "score"]);
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}{}", text(&out.stdout));
    assert_eq!(
        git(&fx.root, &["rev-parse", "HEAD~1"]),
        head,
        "one commit: {stderr}"
    );
    let files = git(&fx.root, &["show", "--name-only", "--format=", "HEAD"]);
    assert!(
        files.lines().count() == 1
            && files.starts_with("docs/boxes/eval/cases/")
            && files.ends_with("-alpha.md"),
        "{files}"
    );
    assert!(
        git(&fx.root, &["log", "-1", "--format=%s"]).contains("eval/cases: score filed 1 entry"),
        "{stderr}"
    );
    assert!(
        stderr.contains("pending: committed at the end of the turn (codescout box flush)"),
        "{stderr}"
    );
    let record = std::fs::read_to_string(fx.root.join(".codescout/box/state/batched/s-eval.jsonl"))
        .expect("a record file for the session");
    assert_eq!(record.lines().count(), 1, "{record}");
    assert!(
        record.contains("\"box\":\"eval/stats\"") && record.contains("-beta.md"),
        "{record}"
    );
    let root = text(&boxed(&fx, &[]).stdout);
    assert!(
        root.lines()
            .any(|l| l == "pending: 1 records of session s-eval"),
        "{root}"
    );

    let out = boxed(&fx, &["eval", "stray"]);
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("not committed: docs/other/x.md is outside the box folder docs/boxes/eval"),
        "{stderr}"
    );
}

// mutation: file every `box.add` entry by the mode of the first collection (commit both, or record
// both). The verb-end commit step is covered by the raw `doc.create` test above, not here.
#[test]
fn a_box_verb_that_files_with_box_add_lands_each_entry_by_its_collection_mode() {
    let fx = fixture();
    opt_in(&fx);
    identity_repo(&fx);
    collection_at(
        &fx,
        "eval/cases",
        &ledger_of("case", "commit: new-entries\n"),
    );
    collection_at(&fx, "eval/stats", &ledger_of("stat", "commit: batched\n"));
    box_verb_at(
        &fx,
        "eval",
        "score",
        "import codescout\n\
         codescout.box.add(collection='cases', entry_kind='case', title='Alpha', body='a')\n\
         codescout.box.add(collection='stats', entry_kind='stat', title='Beta', body='b')\n",
    );
    commit_all(&fx);
    let head = git(&fx.root, &["rev-parse", "HEAD"]);

    let out = boxed_in(&fx, Some("s-eval"), &["eval", "score"]);
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}{}", text(&out.stdout));
    assert_eq!(
        git(&fx.root, &["rev-parse", "HEAD~1"]),
        head,
        "one commit: {stderr}"
    );
    let files = git(&fx.root, &["show", "--name-only", "--format=", "HEAD"]);
    assert!(
        files.lines().count() == 1
            && files.starts_with("docs/boxes/eval/cases/")
            && files.ends_with("-alpha.md"),
        "{files}"
    );
    assert!(
        git(&fx.root, &["log", "-1", "--format=%s"]).contains("eval/cases: add filed 1 entry"),
        "{stderr}"
    );
    let record = std::fs::read_to_string(fx.root.join(".codescout/box/state/batched/s-eval.jsonl"))
        .expect("a record file for the session");
    assert_eq!(record.lines().count(), 1, "{record}");
    assert!(
        record.contains("\"box\":\"eval/stats\"") && record.contains("-beta.md"),
        "{record}"
    );
    let root = text(&boxed(&fx, &[]).stdout);
    assert!(
        root.lines()
            .any(|l| l == "pending: 1 records of session s-eval"),
        "{root}"
    );
}

// mutation: check the created paths of a box verb against their collection only in that
// collection's own commit step; the new entry of `b` is then committed beside the refused path.
#[test]
fn a_box_verb_with_one_refused_path_commits_nothing_in_any_collection() {
    let fx = fixture();
    opt_in(&fx);
    identity_repo(&fx);
    collection_at(&fx, "eval/a", &ledger_of("f", "commit: new-entries\n"));
    collection_at(&fx, "eval/b", &ledger_of("g", "commit: new-entries\n"));
    let old = "docs/boxes/eval/a/2026-11-01-old.md";
    std::fs::write(
        fx.root.join(old),
        "---\nentry_kind: f\ntitle: Old\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\n",
    )
    .unwrap();
    box_verb_at(
        &fx,
        "eval",
        "mixed",
        &format!(
            "import os\nimport codescout\n\
             open(os.environ['CODESCOUT_BOX_CREATED'], 'a').write('{old}\\n')\n\
             codescout.doc.create(collection='eval/b', kind='g', title='New')\n"
        ),
    );
    commit_all(&fx);
    let head = git(&fx.root, &["rev-parse", "HEAD"]);

    let out = boxed(&fx, &["eval", "mixed"]);
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}{}", text(&out.stdout));
    assert_eq!(
        git(&fx.root, &["rev-parse", "HEAD"]),
        head,
        "no commit: {stderr}"
    );
    assert!(
        stderr.contains(&format!(
            "not committed: {old} existed before the verb ran\n"
        )),
        "{stderr}"
    );
    assert!(
        stderr.contains(&format!("  {old} (left in the working tree)\n")),
        "{stderr}"
    );
    let untracked = git(
        &fx.root,
        &["status", "--porcelain", "--", "docs/boxes/eval/b"],
    );
    assert!(
        untracked.starts_with("?? docs/boxes/eval/b/") && untracked.ends_with("-new.md"),
        "the new entry of b stays untracked: {untracked}"
    );
    assert!(
        stderr.lines().any(|l| l.starts_with("  docs/boxes/eval/b/")
            && l.ends_with("-new.md (left in the working tree)")),
        "{stderr}"
    );
}

// mutation: let the code of the last collection's commit step stand for the run (`code = land(..)`);
// the commit of `a` refused by the hook then hides behind the commit of `b`, and the run exits 0.
#[test]
fn a_box_verb_exits_1_when_one_collection_commit_fails_and_the_others_still_commit() {
    let fx = fixture();
    opt_in(&fx);
    identity_repo(&fx);
    collection_at(&fx, "eval/a", &ledger_of("f", "commit: new-entries\n"));
    collection_at(&fx, "eval/b", &ledger_of("g", "commit: new-entries\n"));
    box_verb_at(
        &fx,
        "eval",
        "both",
        "import codescout\n\
         codescout.doc.create(collection='eval/a', kind='f', title='First')\n\
         codescout.doc.create(collection='eval/b', kind='g', title='Second')\n",
    );
    commit_all(&fx);
    // The hooks folder `identity_repo` set: a pre-commit hook that refuses a commit of `a`.
    let hook = fx.root.join(".git/no-hooks/pre-commit");
    std::fs::write(
        &hook,
        "#!/bin/sh\nif git diff --cached --name-only | grep -q '^docs/boxes/eval/a/'; then echo 'no a'; exit 1; fi\nexit 0\n",
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let head = git(&fx.root, &["rev-parse", "HEAD"]);

    let out = boxed(&fx, &["eval", "both"]);
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}{}", text(&out.stdout));
    assert!(
        stderr.contains("git commit refused: pre-commit hook"),
        "{stderr}"
    );
    assert_eq!(
        git(&fx.root, &["rev-parse", "HEAD~1"]),
        head,
        "one commit: {stderr}"
    );
    let files = git(&fx.root, &["show", "--name-only", "--format=", "HEAD"]);
    assert!(
        files.lines().count() == 1
            && files.starts_with("docs/boxes/eval/b/")
            && files.ends_with("-second.md"),
        "the commit of b: {files}"
    );
}

// mutation: run a box script named like a core verb, or leave it out of the box view.
#[test]
fn a_box_verb_with_a_core_name_never_runs_and_the_box_view_lists_it_as_shadowed() {
    let fx = fixture();
    identity_repo(&fx);
    collection_at(&fx, "q/a", &ledger_of("f", ""));
    collection_at(&fx, "q/b", &ledger_of("g", ""));
    box_verb_at(&fx, "q", "list", "print('SCRIPT')\n");
    box_verb_at(&fx, "q", "check", "print('SCRIPT')\n");
    commit_all(&fx);
    for verb in ["list", "check"] {
        let out = boxed(&fx, &["q", verb]);
        assert!(
            !text(&out.stdout).contains("SCRIPT") && !text(&out.stderr).contains("SCRIPT"),
            "{verb}: {}",
            text(&out.stdout)
        );
    }
    let shown = text(&boxed(&fx, &["q"]).stdout);
    assert!(
        shown.contains(
            "shadowed box scripts, never run: docs/boxes/q/scripts/check.py, docs/boxes/q/scripts/list.py\n"
        ),
        "{shown}"
    );
    assert!(!shown.contains("box verbs:"), "{shown}");
}

// The check of a collection reports a core-named script of its box, `check.py` too, as a finding
// that names the file and says it never runs: in text (exit 1) and in `--json`.
// mutation: leave the box's shadowed scripts out of the collection check, its text or its JSON.
#[test]
fn a_collection_check_reports_a_core_named_box_script_that_never_runs() {
    let fx = fixture();
    identity_repo(&fx);
    collection_at(&fx, "q/a", &ledger_of("f", ""));
    box_verb_at(&fx, "q", "check", "print('SCRIPT')\n");
    commit_all(&fx);
    let out = boxed(&fx, &["q/a", "check"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{shown}");
    assert!(!shown.contains("SCRIPT"), "{shown}");
    assert!(
        shown.lines().any(|l| l.contains(
            "docs/boxes/q/scripts/check.py: a box script with the name of a core verb is never run"
        )),
        "{shown}"
    );
    let out = boxed(&fx, &["q/a", "check", "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stdout));
    let v: serde_json::Value = serde_json::from_str(&text(&out.stdout)).unwrap();
    assert_eq!(
        v["box_shadowed"],
        serde_json::json!(["docs/boxes/q/scripts/check.py"]),
        "{v}"
    );
}

// mutation: re-enter `codescout box` from the helper with the bare collection name; with a second
// `bugs` collection in another box that call is ambiguous and files nothing.
#[test]
fn a_verb_add_through_the_helper_reenters_with_the_address() {
    let fx = fixture();
    opt_in(&fx);
    identity_repo(&fx);
    collection_at(&fx, "quality/bugs", BUGS);
    collection_at(&fx, "legacy/bugs", BUGS);
    verb_at(
        &fx,
        "quality/bugs",
        "file",
        "import codescout\nprint(codescout.box.add(title='t', kind='bug', body='b'))\n",
    );
    commit_all(&fx);
    let out = boxed(&fx, &["quality/bugs", "file"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let key = stdout.trim_end();
    assert_eq!(
        entry_files(&fx, "quality/bugs"),
        [format!("docs/boxes/quality/bugs/{key}.md")],
        "{stdout}"
    );
    assert!(entry_files(&fx, "legacy/bugs").is_empty());
}

// mutation: let a write on a bare name that two boxes hold take the first box.
#[test]
fn a_bare_name_two_boxes_hold_refuses_add_and_names_both() {
    let fx = fixture();
    opt_in(&fx);
    identity_repo(&fx);
    let inbox = "---\ntitle: Inbox\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nBody.\n";
    collection_at(&fx, "quality/inbox", inbox);
    collection_at(&fx, "work/inbox", inbox);
    commit_all(&fx);
    let file = body_file(&fx, "Body.\n");
    let out = boxed(
        &fx,
        &[
            "inbox", "add", "--title", "T", "--kind", "note", "--text", "body", &file,
        ],
    );
    let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(
        said.contains("quality/inbox") && said.contains("work/inbox"),
        "{said}"
    );
    assert!(entry_files(&fx, "quality/inbox").is_empty(), "{said}");
    assert!(entry_files(&fx, "work/inbox").is_empty(), "{said}");
    // The address files it.
    let out = boxed(
        &fx,
        &[
            "quality/inbox",
            "add",
            "--title",
            "T",
            "--kind",
            "note",
            "--text",
            "body",
            &file,
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    assert_eq!(entry_files(&fx, "quality/inbox").len(), 1);
    assert!(entry_files(&fx, "work/inbox").is_empty());
}

// mutation: let a write on a bare name that the runtime box holds take another box.
#[test]
fn a_bare_name_the_runtime_box_holds_files_the_entry_there() {
    let fx = fixture();
    identity_repo(&fx);
    opt_in(&fx);
    let inbox = "---\ntitle: Inbox\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nBody.\n";
    collection_at(&fx, "quality/inbox", inbox);
    collection_at(&fx, "runtime/inbox", inbox);
    commit_all(&fx);
    let file = body_file(&fx, "Body.\n");
    let out = boxed(
        &fx,
        &[
            "inbox", "add", "--title", "T", "--kind", "note", "--text", "body", &file,
        ],
    );
    let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert_eq!(entry_files(&fx, "runtime/inbox").len(), 1, "{said}");
    assert!(entry_files(&fx, "quality/inbox").is_empty(), "{said}");
}

// mutation: take the baseline after the verb runs (or not at all) in `run`, or leave a written
// entry out of the snapshot.
#[test]
fn changes_lists_the_entry_that_a_write_verb_of_the_same_session_filed() {
    let fx = fixture();
    identity_repo(&fx);
    opt_in(&fx);
    let inbox = "---\ntitle: Inbox\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nBody.\n";
    collection_at(&fx, "quality/inbox", inbox);
    commit_all(&fx);
    let file = body_file(&fx, "Body.\n");
    // The first box call of the session is a write: the baseline is taken before it runs.
    let add = boxed_in(
        &fx,
        Some("sess-changes"),
        &[
            "inbox",
            "add",
            "--title",
            "Filed by this session",
            "--kind",
            "note",
            "--text",
            "body",
            &file,
        ],
    );
    let said = format!("{}{}", text(&add.stdout), text(&add.stderr));
    assert_eq!(add.status.code(), Some(0), "{said}");
    assert!(
        fx.root
            .join(".codescout/box/seen/sess-changes.json")
            .is_file(),
        "the first call took the baseline: {said}"
    );
    let out = boxed_in(&fx, Some("sess-changes"), &["changes"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(shown.contains("\nquality/inbox\n"), "{shown}");
    assert!(
        shown
            .lines()
            .any(|l| l.starts_with("  + ") && l.ends_with("  note  open  Filed by this session")),
        "the entry the session filed is added: {shown}"
    );
    let again = boxed_in(&fx, Some("sess-changes"), &["changes"]);
    assert!(
        text(&again.stdout).contains("no changes since "),
        "it shows once: {}",
        text(&again.stdout)
    );
    // Another session whose first box call is `changes` took its baseline just before: it sees
    // the entry as already there.
    let other = boxed_in(&fx, Some("sess-late"), &["changes"]);
    assert!(
        text(&other.stdout).contains("no changes since "),
        "{}",
        text(&other.stdout)
    );
}

#[test]
fn state_written_by_a_verb_leaves_git_status_clean() {
    let fx = fixture();
    box_with_verb(
        &fx,
        "mark",
        "import os\nfrom codescout import box\n\
         open(os.path.join(box.state_dir(), 'cursor'), 'w').write('5')\n",
    );
    let out = boxed(&fx, &["l", "mark"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(fx.root.join(".codescout/box/state/l/l/cursor").is_file());
    assert_eq!(git(&fx.root, &["status", "--porcelain"]), "");
}

// mutation: let `save_state` skip the rename, or write in the folder of the verb and not the state folder.
#[test]
fn a_verb_saves_state_through_the_helper_and_git_status_stays_clean() {
    let fx = fixture();
    box_with_verb(
        &fx,
        "mark",
        "from codescout import box\nbox.save_state('cursor', '5')\nbox.save_state('cursor', '6')\n",
    );
    let out = boxed(&fx, &["l", "mark"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let state = fx.root.join(".codescout/box/state/l/l");
    assert_eq!(std::fs::read_to_string(state.join("cursor")).unwrap(), "6");
    let mut names: Vec<String> = std::fs::read_dir(&state)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, [".gitignore", "cursor"], "no temporary file is left");
    assert_eq!(git(&fx.root, &["status", "--porcelain"]), "");
}

#[test]
fn doc_create_records_the_created_file() {
    let fx = fixture();
    opt_in(&fx);
    box_with_verb(
        &fx,
        "mk",
        "import os\nimport codescout\n\
         r = codescout.doc.create(collection=codescout.box.key(), kind='f', title='First')\n\
         print(open(os.environ['CODESCOUT_BOX_CREATED']).read(), end='')\n\
         print(r['rel_path'])\n",
    );
    let out = boxed(&fx, &["l", "mk"]);
    let stdout = text(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\n{stdout}",
        text(&out.stderr)
    );
    let mut lines = stdout.lines();
    let line = lines.next().unwrap();
    assert_eq!(
        stdout.lines().count(),
        2,
        "one recorded path, then rel_path: {stdout}"
    );
    assert!(
        line.starts_with("docs/boxes/l/l/") && line.ends_with("-first.md"),
        "repo-relative path: {stdout}"
    );
    assert_eq!(
        lines.next(),
        Some(line),
        "the recorded path is the result's rel_path"
    );
    assert!(fx.root.join(line).is_file(), "{line} was created");
}

#[test]
fn a_verb_edits_the_status_of_an_entry_alone_and_with_a_body_change() {
    let fx = fixture();
    opt_in(&fx);
    box_with_verb(
        &fx,
        "st",
        "import codescout\n\
         box = codescout.box\n\
         key = box.add(entry_kind='f', title='First', body='Alpha beta.')\n\
         try:\n\
         \x20   box.edit(key, status='fixed')\n\
         except codescout.CodescoutError as e:\n\
         \x20   print('refused', e.exit_code, e.error)\n\
         print(box.edit(key, status='open') == key)\n\
         print(box.edit(key, 'Alpha', 'Gamma', status='open') == key)\n",
    );
    let out = boxed(&fx, &["l", "st"]);
    let stdout = text(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\n{stdout}",
        text(&out.stderr)
    );
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 3, "{stdout}");
    assert!(
        lines[0].starts_with("refused 2 ") && lines[0].contains("fixed is terminal; use close"),
        "{stdout}"
    );
    assert_eq!(lines[1], "True", "{stdout}");
    assert_eq!(lines[2], "True", "{stdout}");
    let stderr = text(&out.stderr);
    assert_eq!(
        stderr.matches("git add -- ").count(),
        2,
        "the refusal ran no write: {stderr}"
    );
}

/// The ledger `l` whose readme binds an `f` in `labelled` to hold the hidden file `input.html`.
const CONTRACT_LEDGER: &str = "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, labelled: open, fixed: terminal}\ninitial_status: open\nfiles:\n  f:\n    statuses: [labelled]\n    required: [input.html]\n    hidden: [input.html]\n---\nBody.\n";

// mutation: `check` does not read the `ref` fields of the live entries.
#[test]
fn the_real_binary_exits_1_when_a_cited_case_is_no_longer_labelled() {
    let fx = fixture();
    box_with_verb_in(
        &fx,
        "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\nfields:\n  case: {type: ref, to: cases, status: [labelled]}\n---\nBody.\n",
        "noop",
        "print('x')\n",
    );
    let write = |rel: &str, text: &str| {
        let p = fx.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    write(
        "docs/boxes/t/cases/readme.md",
        "---\ntitle: C\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {draft: open, labelled: open, retired: terminal}\ninitial_status: draft\n---\nBody.\n",
    );
    let case = |status: &str| {
        format!("---\nentry_kind: f\ntitle: t\nstatus: {status}\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n---\n")
    };
    write("docs/boxes/t/cases/2026-11-01-a.md", &case("labelled"));
    write(
        "docs/boxes/l/l/s.md",
        "---\nentry_kind: f\ntitle: t\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-11-10\ncase: 2026-11-01-a\n---\n",
    );
    let out = boxed(&fx, &["l", "check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));

    write("docs/boxes/t/cases/2026-11-01-a.md", &case("draft"));
    let out = boxed(&fx, &["l", "check"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(
        stdout.contains("docs/boxes/l/l/s.md: case: entry \"2026-11-01-a\" of cases has status \"draft\", not labelled"),
        "{stdout}"
    );
}

// mutation: the gate is skipped on the `edit` the Python helper runs.
#[test]
fn the_real_binary_refuses_a_labelled_edit_through_a_verb_script() {
    let fx = fixture();
    opt_in(&fx);
    box_with_verb_in(
        &fx,
        CONTRACT_LEDGER,
        "lab",
        "import codescout\n\
         box = codescout.box\n\
         key = box.add(entry_kind='f', title='First', body='Alpha beta.')\n\
         try:\n\
         \x20   box.edit(key, status='labelled')\n\
         except codescout.CodescoutError as e:\n\
         \x20   print('refused', e.exit_code, key in e.error, 'labelled' in e.error)\n\
         \x20   print(e.hint)\n",
    );
    let out = boxed(&fx, &["l", "lab"]);
    let stdout = text(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\n{stdout}",
        text(&out.stderr)
    );
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines.first(),
        Some(&"refused 2 True True"),
        "the reason names the entry and the status: {stdout}"
    );
    assert!(
        lines[1..]
            .iter()
            .any(|l| l.contains("input.html") && l.contains("--hidden")),
        "the hint names the missing file: {stdout}"
    );
}

/// The boxes `src` (its contract binds `promoted` to the committed file `required`) and `dst`, both
/// committed, and one entry `Cache rule` in `src` holding the committed file `a.py`; its key.
fn promote_contract_boxes(fx: &Fixture, required: &str) -> String {
    identity_repo(fx);
    for (key, readme) in [
        (
            "src",
            format!("---\ntitle: Src\ncommit: new-entries\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {{open: open, promoted: terminal}}\ninitial_status: open\nfiles:\n  note:\n    statuses: [promoted]\n    required: [{required}]\n---\nBody.\n"),
        ),
        (
            "dst",
            "---\ntitle: Dst\ncommit: new-entries\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nBody.\n".to_string(),
        ),
    ] {
        let dir = fx.root.join(format!("docs/boxes/{key}/{key}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("readme.md"), readme).unwrap();
    }
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "boxes"]);
    let file = body_file(fx, "Cache everything.\n");
    let out = boxed(
        fx,
        &[
            "src",
            "add",
            "--title",
            "Cache rule",
            "--kind",
            "note",
            "--text",
            "body",
            &file,
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let key = text(&out.stdout).trim_end().to_string();
    let files = fx.root.join(format!("docs/boxes/src/src/files/{key}"));
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(files.join("a.py"), "a.py").unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "entry"]);
    key
}

// mutation: remove the pre-flight gate of `steps` in `src/cli/boxes/promote.rs`.
#[test]
fn the_real_binary_refuses_a_promote_the_file_contract_refuses_and_writes_nothing() {
    let fx = fixture();
    opt_in(&fx);
    let key = promote_contract_boxes(&fx, "scan.pdf");
    let source = fx.root.join(format!("docs/boxes/src/src/{key}.md"));
    let before = std::fs::read(&source).unwrap();
    let dst = fx.root.join("docs/boxes/dst/dst");
    let out = boxed(&fx, &["src", "promote", &key, "--to", "dst"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(stdout.starts_with("NOT DONE"), "{stdout}");
    assert!(stdout.contains("scan.pdf"), "the missing file: {stdout}");
    assert_eq!(std::fs::read(&source).unwrap(), before, "source untouched");
    assert_eq!(std::fs::read_dir(&dst).unwrap().count(), 1, "only readme");
    assert_eq!(
        std::fs::read_to_string(fx.root.join(format!("docs/boxes/src/src/files/{key}/a.py")))
            .unwrap(),
        "a.py"
    );
    assert_eq!(git(&fx.root, &["status", "--porcelain", "--", "docs"]), "");
}

// pins the pass side: the gate refuses only what the contract refuses.
#[test]
fn the_real_binary_promotes_a_source_that_keeps_the_file_contract_and_moves_its_files() {
    let fx = fixture();
    opt_in(&fx);
    let key = promote_contract_boxes(&fx, "a.py");
    let out = boxed(&fx, &["src", "promote", &key, "--to", "dst"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let target = stdout.lines().next().unwrap();
    let moved = fx
        .root
        .join(format!("docs/boxes/dst/dst/files/{target}/a.py"));
    assert_eq!(std::fs::read_to_string(moved).unwrap(), "a.py", "{stdout}");
    let source =
        std::fs::read_to_string(fx.root.join(format!("docs/boxes/src/src/{key}.md"))).unwrap();
    assert!(source.contains("\nstatus: promoted\n"), "{source}");
}

#[test]
fn a_verb_writes_its_box_through_the_helpers_of_the_core_verbs() {
    let fx = fixture();
    opt_in(&fx);
    box_with_verb(
        &fx,
        "tour",
        "import codescout\n\
         box = codescout.box\n\
         key = box.add(entry_kind='f', title='First', body='Alpha beta.')\n\
         print(key)\n\
         try:\n\
         \x20   box.add(entry_kind='f', title='first', body='again')\n\
         except codescout.CodescoutError as e:\n\
         \x20   print('refused', e.exit_code, e.error)\n\
         print(box.now(key, 'under\\tway') == key)\n\
         print(box.edit(key, 'Alpha', 'Gamma') == key)\n\
         print(box.close(key, 'fixed', 'done') == key)\n\
         try:\n\
         \x20   box.close(key, 'fixed')\n\
         except codescout.CodescoutError as e:\n\
         \x20   print('refused', e.exit_code, e.error)\n",
    );
    let out = boxed(&fx, &["l", "tour"]);
    let stdout = text(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\n{stdout}",
        text(&out.stderr)
    );
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 6, "{stdout}");
    let key = lines[0];
    assert!(
        key.ends_with("-first"),
        "the key of the new entry: {stdout}"
    );
    assert!(
        lines[1].starts_with("refused 2 a live entry already has this title"),
        "{stdout}"
    );
    assert_eq!(&lines[2..5], ["True", "True", "True"], "{stdout}");
    assert!(
        lines[5].starts_with("refused 2 ") && lines[5].contains("closed already"),
        "{stdout}"
    );
    let file =
        std::fs::read_to_string(fx.root.join("docs/boxes/l/l").join(format!("{key}.md"))).unwrap();
    assert!(file.contains("status: fixed"), "{file}");
    assert!(file.contains("Gamma beta."), "{file}");
    assert!(file.contains("under\tway"), "a tab stays a tab: {file}");
    assert!(file.contains("## Closed"), "{file}");
    // No helper commits or stages: the box does not say `commit: new-entries`.
    // What the core printed for each of now, edit and close reaches the verb's stderr as the user
    // sees it: the one line to run of each, and the note of add's commit step.
    let stderr = text(&out.stderr);
    let path = format!("docs/boxes/l/l/{key}.md");
    // The helper re-enters with the address the verb ran under, so the lines name `l/l`.
    for verb in ["now", "edit", "close"] {
        let line = format!(
            "git add -- {path} && git commit -m 'docs(trackers): l/l: {verb} {key}' -- {path}"
        );
        assert_eq!(
            stderr.lines().filter(|l| *l == line).count(),
            1,
            "the commit line of {verb}: {stderr}"
        );
    }
    assert_eq!(
        stderr
            .lines()
            .filter(|l| l.starts_with("not committed: "))
            .collect::<Vec<_>>(),
        ["not committed: the box's readme does not say commit: new-entries"],
        "the note of add's commit step: {stderr}"
    );
    let dirty = git(&fx.root, &["status", "--porcelain", "--", "docs"]);
    assert_eq!(dirty.lines().count(), 1, "one untracked entry: {dirty}");
    assert!(git(&fx.root, &["diff", "--cached", "--name-only"]).is_empty());
}

#[test]
fn a_verb_that_files_through_the_add_helper_in_a_committing_box_commits_one_entry_once() {
    let fx = fixture();
    opt_in(&fx);
    committing_box(&fx);
    std::fs::write(
        fx.root.join("docs/boxes/l/l/scripts/mk.py"),
        "import codescout\n\
         print(codescout.box.add(entry_kind='f', title='First', body='b'))\n",
    )
    .unwrap();
    git(&fx.root, &["add", "docs/boxes/l/l/scripts/mk.py"]);
    git(&fx.root, &["commit", "-q", "-m", "the verb"]);
    let head = git(&fx.root, &["rev-parse", "HEAD"]);
    let out = boxed(&fx, &["l", "mk"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\n{}",
        text(&out.stderr),
        text(&out.stdout)
    );
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD~1"]), head, "one commit");
    assert!(
        text(&out.stderr).contains("committed ") && text(&out.stderr).contains("1 new file(s)"),
        "the note of the commit step reaches the verb's stderr: {}",
        text(&out.stderr)
    );
    let files = git(&fx.root, &["show", "--name-only", "--format=", "HEAD"]);
    assert_eq!(files.lines().count(), 1, "{files}");
    assert_eq!(git(&fx.root, &["status", "--porcelain", "--", "docs"]), "");
}

/// The ledger `l` with a verb that files one entry, `commit: new-entries` in its readme, and a
/// local identity and hooks folder so no machine configuration is read.
fn committing_box(fx: &Fixture) {
    committing_box_as(fx, "new-entries");
}

/// [`committing_box`] with `commit: <mode>` in the readme.
fn committing_box_as(fx: &Fixture, mode: &str) {
    box_with_verb(
        fx,
        "mk",
        "import codescout\n\
         codescout.doc.create(collection=codescout.box.key(), kind='f', title='First')\n",
    );
    let readme = fx.root.join("docs/boxes/l/l/readme.md");
    let text = std::fs::read_to_string(&readme).unwrap();
    std::fs::write(
        &readme,
        text.replace(
            "initial_status: open\n",
            &format!("initial_status: open\ncommit: {mode}\n"),
        ),
    )
    .unwrap();
    git(&fx.root, &["config", "user.name", "t"]);
    git(&fx.root, &["config", "user.email", "t@example.com"]);
    git(&fx.root, &["config", "commit.gpgsign", "false"]);
    let hooks = fx.root.join(".git/hooks");
    git(
        &fx.root,
        &["config", "core.hooksPath", hooks.to_str().unwrap()],
    );
    git(&fx.root, &["add", "docs/boxes/l/l/readme.md"]);
    git(&fx.root, &["commit", "-q", "-m", "commit on"]);
}

/// The script verb of a batched box (`frictions note` is one) files its entry through
/// `codescout.doc.create`: the entry is recorded, nothing is committed, and `box flush` commits it.
#[test]
fn frictions_note_style_verb_records_and_flush_commits() {
    let fx = fixture();
    opt_in(&fx);
    committing_box_as(&fx, "batched");
    let head = git(&fx.root, &["rev-parse", "HEAD"]);
    let out = boxed_in(&fx, Some("s-batch"), &["l", "mk"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\n{}",
        text(&out.stderr),
        text(&out.stdout)
    );
    assert!(
        text(&out.stderr)
            .contains("pending: committed at the end of the turn (codescout box flush)"),
        "{}",
        text(&out.stderr)
    );
    assert!(
        !text(&out.stderr).contains("batched"),
        "the refusal text of the commit step does not reach the person: {}",
        text(&out.stderr)
    );
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head, "no commit yet");
    let record =
        std::fs::read_to_string(fx.root.join(".codescout/box/state/batched/s-batch.jsonl"))
            .expect("a record file for the session");
    assert_eq!(record.lines().count(), 1, "{record}");
    assert!(
        record.contains("\"verb\":\"mk\"") && record.contains("-first.md"),
        "{record}"
    );
    assert!(
        git(&fx.root, &["status", "--porcelain", "--", "docs"]).starts_with("?? docs/boxes/l/l/"),
        "the entry is in the working tree, untracked"
    );

    let out = boxed_in(&fx, Some("s-batch"), &["flush"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\n{}",
        text(&out.stderr),
        text(&out.stdout)
    );
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD~1"]), head, "one commit");
    let files = git(&fx.root, &["show", "--name-only", "--format=", "HEAD"]);
    assert!(
        files.lines().count() == 1
            && files.starts_with("docs/boxes/l/l/")
            && files.ends_with("-first.md"),
        "{files}"
    );
    assert_eq!(git(&fx.root, &["status", "--porcelain", "--", "docs"]), "");
    assert!(
        !fx.root
            .join(".codescout/box/state/batched/s-batch.jsonl")
            .exists(),
        "the flush removed the committed record"
    );
}

#[test]
fn a_verb_that_files_an_entry_commits_exactly_that_entry() {
    let fx = fixture();
    opt_in(&fx);
    committing_box(&fx);
    let head = git(&fx.root, &["rev-parse", "HEAD"]);
    let out = boxed(&fx, &["l", "mk"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_ne!(
        git(&fx.root, &["rev-parse", "HEAD"]),
        head,
        "a commit was made"
    );
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD~1"]), head);
    let files = git(&fx.root, &["show", "--name-only", "--format=", "HEAD"]);
    assert_eq!(files.lines().count(), 1, "{files}");
    assert!(
        files.starts_with("docs/boxes/l/l/") && files.ends_with("-first.md"),
        "{files}"
    );
    assert!(
        git(&fx.root, &["log", "-1", "--format=%s"]).ends_with("l: mk filed 1 entry"),
        "{}",
        git(&fx.root, &["log", "-1", "--format=%s"])
    );
    assert_eq!(git(&fx.root, &["status", "--porcelain", "--", "docs"]), "");
}

#[test]
fn a_hook_that_refuses_leaves_the_entry_uncommitted_and_the_exit_non_zero() {
    let fx = fixture();
    opt_in(&fx);
    committing_box(&fx);
    let hook = fx.root.join(".git/hooks/pre-commit");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, "#!/bin/sh\necho nope\nexit 1\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let head = git(&fx.root, &["rev-parse", "HEAD"]);
    let out = boxed(&fx, &["l", "mk"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("nope"), "{}", text(&out.stderr));
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head);
    assert!(
        git(&fx.root, &["status", "--porcelain", "--", "docs"]).starts_with("?? docs/boxes/l/l/"),
        "{}",
        git(&fx.root, &["status", "--porcelain", "--", "docs"])
    );
}

#[test]
fn a_refused_commit_step_leaves_an_error_row_that_says_why() {
    let fx = fixture();
    opt_in(&fx);
    committing_box(&fx);
    let hook = fx.root.join(".git/hooks/pre-commit");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, "#!/bin/sh\necho nope\nexit 1\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    with_usage_db(&fx);
    let out = boxed(&fx, &["l", "mk"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].outcome, "error", "{:?}", rows[0]);
    let msg = rows[0].error_msg.as_deref().unwrap_or_default();
    assert!(
        msg.starts_with("exit code 1: not committed: "),
        "the verb exited 0 and its commit step failed: the row says what the step said, not only the code: {msg:?}"
    );
}

#[test]
fn the_log_holds_through_the_door() {
    let fx = fixture();
    opt_in(&fx);
    box_with_verb(
        &fx,
        "life",
        "import codescout\n\
         r = codescout.doc.create(collection=codescout.box.key(), kind='f', title='Life')\n\
         doc_id = r.get('id') or r['key']\n\
         codescout.doc.update(id=doc_id, patch={'status': 'waiting', 'extra': {'revisit_by': '2099-01-01'}})\n\
         codescout.doc.update(id=doc_id, patch={'status': 'open'})\n\
         print(r['rel_path'])\n",
    );
    let out = boxed(&fx, &["l", "life"]);
    let stdout = text(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\n{stdout}",
        text(&out.stderr)
    );
    // `rel_path` is git-root-relative; the fixture project is its own git root.
    let entry = std::fs::read_to_string(fx.root.join(stdout.trim())).unwrap();
    let front = entry.split("\n---").next().unwrap();
    let log: Vec<&str> = front
        .lines()
        .skip_while(|l| !l.starts_with("log:"))
        .skip(1)
        .take_while(|l| l.starts_with(' ') || l.starts_with('-'))
        .collect();
    assert_eq!(log.len(), 3, "three log items: {entry}");
    assert!(log[0].contains("created"), "{entry}");
    assert_eq!(
        log.iter().filter(|l| l.contains(" -> ")).count(),
        2,
        "{entry}"
    );
}

#[test]
fn box_help_states_the_safety_rules() {
    let fx = fixture();
    let out = boxed(&fx, &["--help"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    // The help wraps at the width clap picks, so compare the words, not the line breaks.
    let help = text(&out.stdout)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for sentence in [
        "A verb runs with your full rights.",
        "A permission rule that allows every `codescout box` call allows every script in the repository.",
        "git config codescout.boxCommit false",
    ] {
        assert!(help.contains(sentence), "missing {sentence:?} in: {help}");
    }
}

#[test]
fn verb_help_flag_prints_the_verbs_help_not_the_help_of_box() {
    let fx = fixture();
    box_with_verb(&fx, "note", "\"\"\"Files a note.\"\"\"\n");
    // A core verb: its own usage, not the help of `box`.
    let out = boxed(&fx, &["l", "list", "--help"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout} {}", text(&out.stderr));
    assert!(stdout.contains("codescout box <key> list"), "{stdout}");
    assert!(!stdout.contains("Project root override"), "{stdout}");
    // A script verb: its module docstring.
    let out = boxed(&fx, &["l", "note", "--help"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout} {}", text(&out.stderr));
    assert!(stdout.contains("Files a note."), "{stdout}");
    assert!(!stdout.contains("Project root override"), "{stdout}");
    // `box --help` is still the help of `box`.
    let out = boxed(&fx, &["--help"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("Project root override"), "{stdout}");
    assert!(stdout.contains("Usage: codescout box"), "{stdout}");
}

#[test]
fn box_help_and_a_key_help_print_the_card_through_the_binary() {
    let fx = fixture();
    box_with_verb(&fx, "note", "print(1)\n");
    for args in [&["help"][..], &["l", "help"][..], &["l", "--help"][..]] {
        let out = boxed(&fx, args);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {stdout}");
        assert!(
            stdout.starts_with("box core: the verbs every box has"),
            "{args:?}: {stdout}"
        );
    }
    assert!(
        !fx.state.path().join("codescout/venvs").exists(),
        "no Python ran"
    );
}

#[test]
fn a_missing_verb_is_not_done_through_the_binary() {
    let fx = fixture();
    box_with_verb(&fx, "real", "print(1)\n");
    let out = boxed(&fx, &["l", "nope"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(stdout.starts_with("NOT DONE — "), "{stdout}");
    assert!(
        stdout.contains("nope") && stdout.contains("real"),
        "{stdout}"
    );
    assert!(
        !fx.state.path().join("codescout/venvs").exists(),
        "no Python ran"
    );
}
#[test]
fn check_py_runs_after_the_findings() {
    let fx = fixture();
    box_with_verb(
        &fx,
        "check",
        "import sys\nprint('RAN check.py')\nprint('ERR check.py', file=sys.stderr)\n",
    );
    // A hand-edited status: the log ends at open, the status says fixed.
    std::fs::write(
        fx.root.join("docs/boxes/l/l/a.md"),
        "---\nentry_kind: f\ntitle: t\nstatus: fixed\nstatus_since: 2026-11-10\ncreated: 2026-11-10\nlog:\n- 2026-11-10 open created codescout:a\n---\n",
    )
    .unwrap();
    let out = boxed(&fx, &["l", "check"]);
    let stdout = text(&out.stdout);
    // check.py exits 0 with findings present: the findings decide.
    assert_eq!(
        out.status.code(),
        Some(1),
        "{stdout}\n{}",
        text(&out.stderr)
    );
    let scope = stdout.find("check: l (").expect(&stdout);
    let finding = stdout.find("the log ends at").expect(&stdout);
    let ran = stdout.find("RAN check.py").expect(&stdout);
    assert_eq!(scope, 0, "{stdout}");
    assert!(finding < ran, "findings first, then check.py: {stdout}");
    assert!(text(&out.stderr).contains("ERR check.py"));
}

#[test]
fn the_check_py_code_passes_through_and_a_clean_box_with_check_py_exits_0() {
    let fx = fixture();
    box_with_verb(&fx, "check", "raise SystemExit(3)\n");
    let out = boxed(&fx, &["l", "check"]);
    assert_eq!(out.status.code(), Some(3), "{}", text(&out.stdout));
    assert!(text(&out.stdout).contains("no findings."));

    std::fs::write(
        fx.root.join("docs/boxes/l/l/scripts/check.py"),
        "print('fine')\n",
    )
    .unwrap();
    let out = boxed(&fx, &["--json", "l", "check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    // The whole stdout is one document; the script's text went to stderr.
    let v: serde_json::Value = serde_json::from_str(&text(&out.stdout)).unwrap();
    assert_eq!(v["box_check"], serde_json::json!({"code": 0, "ran": true}));
    assert!(text(&out.stderr).contains("fine"), "{}", text(&out.stderr));
    assert!(!text(&out.stdout).contains("fine"));
}

#[test]
fn findings_with_a_failing_check_py_exit_with_the_script_code() {
    let fx = fixture();
    box_with_verb(&fx, "check", "raise SystemExit(3)\n");
    std::fs::write(
        fx.root.join("docs/boxes/l/l/a.md"),
        "---\nentry_kind: f\ntitle: t\nstatus: fixed\nstatus_since: 2026-11-10\ncreated: 2026-11-10\nlog:\n- 2026-11-10 open created codescout:a\n---\n",
    )
    .unwrap();
    let out = boxed(&fx, &["l", "check"]);
    let stdout = text(&out.stdout);
    assert!(stdout.contains("the log ends at"), "{stdout}");
    assert_eq!(out.status.code(), Some(3), "{stdout}");
}

/// The ledger `key` with a readme body of `body_bytes` bytes (after the frontmatter, untrimmed).
fn ledger_with_body(fx: &Fixture, key: &str, body_bytes: usize) {
    let dir = fx.root.join("docs/boxes").join(key).join(key);
    std::fs::create_dir_all(&dir).unwrap();
    let readme = LEDGER.replace("Body.\n", &format!("{}\n", "x".repeat(body_bytes - 1)));
    std::fs::write(dir.join("readme.md"), readme).unwrap();
}

#[test]
fn check_reports_a_readme_body_above_3000_bytes_through_the_binary() {
    let fx = fixture();
    ledger_with_body(&fx, "l", 3001);
    let out = boxed(&fx, &["l", "check"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(
        stdout.contains("readme over budget (1):\n- docs/boxes/l/l/readme.md: the body is 3001 bytes, above the limit of 3000 bytes"),
        "{stdout}"
    );
    let out = boxed(&fx, &["--json", "l", "check"]);
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_str(&text(&out.stdout)).unwrap();
    assert_eq!(
        v["readme_over_budget"],
        serde_json::json!({"path": "docs/boxes/l/l/readme.md", "bytes": 3001, "limit": 3000}),
        "{v}"
    );
    // 3,000 bytes is within the budget; from 2,700 bytes `check` adds a note and no finding.
    ledger_with_body(&fx, "l", 3000);
    let out = boxed(&fx, &["l", "check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    assert!(text(&out.stdout).contains("no findings."));
    assert!(text(&out.stdout).contains("the body is 3000 of 3000 bytes."));
    assert!(
        !fx.state.path().join("codescout/venvs").exists(),
        "no Python ran"
    );
}

// mutation: let `codescout box scratch check` reach a checkout box keyed `scratch`.
#[test]
fn a_box_keyed_scratch_is_shadowed_by_the_scratch_command_through_the_binary() {
    let fx = fixture();
    ledger_with_body(&fx, "scratch", 100);
    let out = boxed(&fx, &["scratch", "check"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(stdout.starts_with("NOT DONE — "), "{stdout}");
    assert_eq!(stdout.lines().count(), 1, "{stdout}");
    assert!(
        !stdout.contains("no findings"),
        "the box is not reached: {stdout}"
    );
    let out = boxed(&fx, &["--json", "scratch", "check"]);
    assert_eq!(out.status.code(), Some(2));
    let v: serde_json::Value = serde_json::from_str(&text(&out.stdout)).unwrap();
    assert_eq!(v["done"], false, "{v}");
}

#[test]
fn a_box_without_check_py_reports_ran_false_and_an_unknown_box_is_not_shown() {
    let fx = fixture();
    box_with_verb(&fx, "real", "print(1)\n");
    let out = boxed(&fx, &["--json", "l", "check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let v: serde_json::Value = serde_json::from_str(&text(&out.stdout)).unwrap();
    assert_eq!(
        v["box_check"],
        serde_json::json!({"code": null, "ran": false})
    );
    assert!(
        !fx.state.path().join("codescout/venvs").exists(),
        "no Python ran"
    );
    for key in ["nope", "l/../x"] {
        let out = boxed(&fx, &[key, "check"]);
        assert_eq!(out.status.code(), Some(2), "{key}");
        assert!(text(&out.stdout).starts_with("NOT SHOWN — "), "{key}");
    }
}

#[test]
fn names_that_are_not_plain_are_not_done_through_the_binary() {
    let fx = fixture();
    box_with_verb(&fx, "real", "print(1)\n");
    for args in [
        ["l", "../real"],
        ["../l", "real"],
        ["l/l/", "real"],
        ["l", "a:b"],
    ] {
        let out = boxed(&fx, &args);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {stdout}");
        assert!(stdout.starts_with("NOT DONE — "), "{args:?}: {stdout}");
        assert!(stdout.contains("plain name"), "{args:?}: {stdout}");
    }
}

#[test]
fn a_markdown_file_in_a_scripts_folder_is_no_document_and_takes_no_key() {
    let fx = fixture();
    box_with_verb(&fx, "real", "print(1)\n");
    for rel in [
        "docs/boxes/l/l/scripts/readme.md",
        "docs/boxes/l/scripts/README.md",
        "docs/boxes/scripts/notes.md",
    ] {
        let p = fx.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "# not a document\n").unwrap();
    }
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "scripts"]);
    // The door reads come from the derived index, which the checkout must opt in to.
    opt_in(&fx);
    let out = boxed(&fx, &["l/l", "check"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("no findings"), "{stdout}");
    assert!(!stdout.contains("scripts/"), "{stdout}");
    assert!(!stdout.contains("README"), "{stdout}");
    let got = door(&fx, &serde_json::json!({"action": "get", "id": "scripts"}));
    let shown = format!("{}{}", text(&got.stdout), text(&got.stderr));
    assert!(shown.contains("\"ok\":false"), "{shown}");
    assert!(
        shown.contains(
            "no committed or working-tree document of this checkout has the key `scripts`"
        ),
        "{shown}"
    );
}

#[test]
fn a_box_or_a_collection_named_scripts_is_refused() {
    let fx = repo_fixture();
    opt_in(&fx);
    for key in ["scripts/x", "x/scripts"] {
        let out = boxed(&fx, &["new", "worklog", key, "--title", "T"]);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{key}: {shown}");
        assert!(shown.contains("scripts"), "{key}: {shown}");
    }
}

const CARD_START: &str = "box core: the verbs every box has";
const CORE_LINE: &str =
    "core: add check close decisions edit end find graph help list now promote reaffirm show supersede timeline (codescout box help)\n";

#[test]
fn the_card_is_printed_at_the_first_box_call_of_a_session_through_the_binary() {
    let fx = fixture();
    box_with_verb(&fx, "note", "print('RAN note')\n");
    // A script verb writes to the terminal itself: the card is on stdout before its text.
    let out = boxed_in(&fx, Some("sess-bin"), &["l", "note"]);
    let stdout = text(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{stdout}\n{}",
        text(&out.stderr)
    );
    assert!(stdout.starts_with(CARD_START), "{stdout}");
    let ran = stdout.find("RAN note").expect(&stdout);
    assert!(
        stdout[..ran].ends_with("\n\n"),
        "the card, a blank line, then the verb: {stdout}"
    );
    assert!(
        fx.state
            .path()
            .join("codescout/guide_hints/box-sess-bin.json")
            .is_file(),
        "the ledger is under the state directory"
    );
    // The same session (a subagent shares it) gets the one line; another session the card.
    let out = boxed_in(&fx, Some("sess-bin"), &["l"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.starts_with(CORE_LINE), "{stdout}");
    assert!(!stdout.contains(CARD_START), "{stdout}");
    assert!(stdout.contains("own verbs:\n- note:\n"), "{stdout}");
    let out = boxed_in(&fx, Some("sess-other"), &["l", "list", "--all", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&text(&out.stdout)).expect("one JSON object");
    assert!(
        v["core_card"].as_str().unwrap().starts_with(CARD_START),
        "{v}"
    );
}

// ---- the usage row of a core verb run ------------------------------------------------------------

/// Give the project a `usage.db`, made the way a server makes it. `codescout box` records only into
/// a database that exists and never creates one.
fn with_usage_db(fx: &Fixture) {
    drop(codescout::usage::db::open_db(&fx.root).unwrap());
}

/// One `tool_calls` row as these tests read it.
#[derive(Debug)]
struct UsageRow {
    tool_name: String,
    outcome: String,
    error_msg: Option<String>,
    cc_session_id: Option<String>,
    input: serde_json::Value,
}

/// Every row of the project's `usage.db` whose tool is `call:box`, oldest first.
fn box_rows(fx: &Fixture) -> Vec<UsageRow> {
    tool_rows(fx, "call:box")
}

/// A `call:box` row's `input` split into the recorded call (`key`, `verb`, `args`) and the
/// repo-relative paths the run wrote. A run that wrote nothing (a refusal, a read verb) has no
/// `written_paths` key, so its list is empty.
fn call_and_written_paths(row: &UsageRow) -> (serde_json::Value, Vec<String>) {
    let mut call = row.input.clone();
    let written = call
        .as_object_mut()
        .and_then(|o| o.remove("written_paths"))
        .map(|v| {
            v.as_array()
                .expect("written_paths is an array")
                .iter()
                .map(|p| p.as_str().expect("a path is a string").to_string())
                .collect()
        })
        .unwrap_or_default();
    (call, written)
}

/// Every row of the project's `usage.db` whose tool is `tool` (a stored name, `call:` included),
/// oldest first.
fn tool_rows(fx: &Fixture, tool: &str) -> Vec<UsageRow> {
    let path = fx.root.join(".codescout/usage.db");
    let conn =
        rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT tool_name, outcome, error_msg, cc_session_id, COALESCE(input_json, 'null') \
             FROM tool_calls WHERE tool_name = ?1 ORDER BY id",
        )
        .unwrap();
    let rows = stmt
        .query_map([tool], |r| {
            let input: String = r.get(4)?;
            Ok(UsageRow {
                tool_name: r.get(0)?,
                outcome: r.get(1)?,
                error_msg: r.get(2)?,
                cc_session_id: r.get(3)?,
                input: serde_json::from_str(&input).unwrap(),
            })
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    rows
}

#[test]
fn a_core_verb_run_leaves_one_call_box_row_with_its_key_and_verb() {
    let fx = fixture();
    box_with_verb(&fx, "note", "print('RAN note')\n");
    with_usage_db(&fx);
    let out = boxed_in(&fx, Some("sess-row"), &["l", "list", "--all"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 1, "one row for one run: {rows:?}");
    let row = &rows[0];
    assert_eq!(row.tool_name, "call:box");
    assert_eq!(row.outcome, "success", "{row:?}");
    assert_eq!(row.error_msg, None, "{row:?}");
    assert_eq!(row.cc_session_id.as_deref(), Some("sess-row"), "{row:?}");
    assert_eq!(
        row.input,
        serde_json::json!({"key": "l", "verb": "list", "args": ["--all"]}),
        "{row:?}"
    );
    // The other core verbs and `help`, in the two spellings of `help`, each leave one row.
    for args in [
        &["l", "show"][..],
        &["l", "find", "zzz"],
        &["l", "help"],
        &["help"],
        &["help", "show"],
        &["l", "check"],
    ] {
        boxed(&fx, args);
    }
    let rows = box_rows(&fx);
    let seen: Vec<(String, String, serde_json::Value)> = rows[1..]
        .iter()
        .map(|r| {
            (
                r.input["key"].to_string(),
                r.input["verb"].as_str().unwrap().to_string(),
                r.input["args"].clone(),
            )
        })
        .collect();
    let want =
        |key: &str, verb: &str, args: serde_json::Value| (key.to_string(), verb.to_string(), args);
    assert_eq!(
        seen,
        vec![
            want("\"l\"", "show", serde_json::json!([])),
            want("\"l\"", "find", serde_json::json!(["zzz"])),
            want("\"l\"", "help", serde_json::json!([])),
            want("null", "help", serde_json::json!([])),
            want("null", "help", serde_json::json!(["show"])),
            want("\"l\"", "check", serde_json::json!([])),
        ],
        "{rows:?}"
    );
}

#[test]
fn every_spelling_of_the_help_of_a_core_verb_leaves_the_same_row() {
    let fx = fixture();
    box_with_verb(&fx, "note", "print('RAN note')\n");
    with_usage_db(&fx);
    for args in [
        &["l", "show", "--help"][..],
        &["l", "show", "-h"],
        &["l", "help", "show"],
        &["l", "show", "x", "--help"],
    ] {
        let out = boxed(&fx, args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{args:?}: {}",
            text(&out.stdout)
        );
    }
    let inputs: Vec<serde_json::Value> = box_rows(&fx).into_iter().map(|r| r.input).collect();
    let help_of_show = serde_json::json!({"key": "l", "verb": "help", "args": ["show"]});
    assert_eq!(
        inputs,
        vec![
            help_of_show.clone(),
            help_of_show.clone(),
            help_of_show,
            serde_json::json!({"key": "l", "verb": "help", "args": ["show", "x"]}),
        ]
    );
}

#[test]
fn a_refused_core_verb_leaves_a_row_with_the_reason() {
    let fx = fixture();
    box_with_verb(&fx, "note", "print('RAN note')\n");
    with_usage_db(&fx);
    // The first call of a session prints the refusal first and the card after it: the row keeps the
    // reason alone.
    let out = boxed_in(&fx, Some("sess-ref"), &["l", "show"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(
        stdout.starts_with("NOT DONE — "),
        "the refusal came first: {stdout}"
    );
    assert!(
        stdout.contains(CARD_START),
        "the card follows the refusal: {stdout}"
    );
    let reason = stdout
        .lines()
        .find_map(|l| l.strip_prefix("NOT DONE — "))
        .unwrap_or_else(|| panic!("a refusal line: {stdout}"));
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].outcome, "error", "{:?}", rows[0]);
    assert_eq!(
        rows[0].error_msg.as_deref(),
        Some(format!("exit code 2: {reason}").as_str()),
        "{:?}",
        rows[0]
    );
    assert_eq!(
        rows[0].input,
        serde_json::json!({"key": "l", "verb": "show", "args": []})
    );
    // The same refusal under `--json`, with the card as a key: the reason is the same text.
    let out = boxed_in(&fx, Some("sess-ref2"), &["l", "show", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&text(&out.stdout)).expect("one JSON object");
    let reason = v["not_done"].as_str().unwrap();
    let rows = box_rows(&fx);
    assert_eq!(
        rows[1].error_msg.as_deref(),
        Some(format!("exit code 2: {reason}").as_str()),
        "{:?}",
        rows[1]
    );
    // A box that cannot be shown is a refusal too, and its row names the key it was asked for.
    let out = boxed(&fx, &["nope"]);
    assert_eq!(out.status.code(), Some(2));
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert_eq!(
        rows[2].input,
        serde_json::json!({"key": "nope", "verb": "open", "args": []})
    );
    assert!(
        rows[2]
            .error_msg
            .as_deref()
            .is_some_and(|m| m.starts_with("exit code 2: ") && m.contains("nope")),
        "{:?}",
        rows[2]
    );
}

#[test]
fn a_check_that_reports_findings_leaves_a_success_row_and_a_refused_check_an_error_row() {
    let fx = fixture();
    box_with_verb(&fx, "note", "print('RAN note')\n");
    std::fs::write(
        fx.root.join("docs/boxes/l/l/a.md"),
        "---\nentry_kind: f\ntitle: t\nstatus: fixed\nstatus_since: 2026-11-10\ncreated: 2026-11-10\nlog:\n- 2026-11-10 open created codescout:a\n---\n",
    )
    .unwrap();
    with_usage_db(&fx);
    // The check ran and reported a finding: exit 1, and a success row, so that a finding is not
    // taken for a failed call by whatever reads the failed rows of a session.
    let out = boxed(&fx, &["l", "check"]);
    let stdout = text(&out.stdout);
    assert!(stdout.contains("the log ends at"), "{stdout}");
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].outcome, "success", "{:?}", rows[0]);
    assert_eq!(rows[0].error_msg, None, "{:?}", rows[0]);
    assert_eq!(
        rows[0].input,
        serde_json::json!({"key": "l", "verb": "check", "args": []})
    );
    // A check that cannot run (a box that cannot be shown) is a refusal, exit 2: an error row
    // with its reason.
    let out = boxed(&fx, &["nope", "check"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    let reason = stdout
        .strip_prefix("NOT SHOWN — ")
        .expect(&stdout)
        .trim_end();
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[1].outcome, "error", "{:?}", rows[1]);
    assert_eq!(
        rows[1].error_msg.as_deref(),
        Some(format!("exit code 2: {reason}").as_str()),
        "{:?}",
        rows[1]
    );
}

#[test]
fn a_json_flag_is_never_part_of_the_recorded_args() {
    let fx = fixture();
    box_with_verb(&fx, "note", "print('RAN note')\n");
    with_usage_db(&fx);
    for args in [
        &["l", "list", "--all", "--json"][..],
        &["l", "list", "--json", "--all"],
        &["l", "help", "show", "--json"],
        &["l", "show", "--help", "--json"],
    ] {
        let out = boxed(&fx, args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{args:?}: {}",
            text(&out.stdout)
        );
    }
    let inputs: Vec<serde_json::Value> = box_rows(&fx).into_iter().map(|r| r.input).collect();
    assert_eq!(
        inputs,
        vec![
            serde_json::json!({"key": "l", "verb": "list", "args": ["--all"]}),
            serde_json::json!({"key": "l", "verb": "list", "args": ["--all"]}),
            serde_json::json!({"key": "l", "verb": "help", "args": ["show"]}),
            serde_json::json!({"key": "l", "verb": "help", "args": ["show"]}),
        ]
    );
}

#[test]
fn a_script_verb_run_leaves_one_call_box_row_with_key_verb_and_arguments() {
    let fx = fixture();
    box_with_verb(&fx, "file", "import sys\nprint(sys.argv[1:])\n");
    with_usage_db(&fx);
    let out = boxed_in(&fx, Some("sess-verb"), &["l", "file", "--x", "two words"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\n{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 1, "one row for one run: {rows:?}");
    let row = &rows[0];
    assert_eq!(row.outcome, "success", "{row:?}");
    assert_eq!(row.error_msg, None, "{row:?}");
    assert_eq!(row.cc_session_id.as_deref(), Some("sess-verb"), "{row:?}");
    assert_eq!(
        row.input,
        serde_json::json!({"key": "l", "verb": "file", "args": ["--x", "two words"]}),
        "a script verb keeps its own `--x`, and a `--help` or `--json` among its arguments stays: {row:?}"
    );
}

#[test]
fn a_refused_verb_row_holds_the_not_done_line_of_its_stdout() {
    let fx = fixture();
    box_with_verb(
        &fx,
        "file",
        "print('NOT DONE — a live entry has this title')\nraise SystemExit(2)\n",
    );
    with_usage_db(&fx);
    let out = boxed(&fx, &["l", "file"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].outcome, "error", "{:?}", rows[0]);
    assert_eq!(
        rows[0].error_msg.as_deref(),
        Some("exit code 2: NOT DONE — a live entry has this title"),
        "{:?}",
        rows[0]
    );
}

#[test]
fn a_traceback_row_holds_the_end_of_stderr() {
    let fx = fixture();
    box_with_verb(&fx, "file", "raise RuntimeError('boom here')\n");
    with_usage_db(&fx);
    let out = boxed(&fx, &["l", "file"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert!(
        text(&out.stderr).contains("RuntimeError: boom here"),
        "the traceback still reaches the caller: {}",
        text(&out.stderr)
    );
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    let msg = rows[0].error_msg.as_deref().unwrap_or_default();
    assert!(msg.starts_with("exit code 1: "), "{:?}", rows[0]);
    assert!(msg.contains("RuntimeError: boom here"), "{:?}", rows[0]);
    assert!(msg.chars().count() <= "exit code 1: ".len() + 400, "{msg}");
}

#[test]
fn the_py_process_a_box_starts_writes_no_py_row() {
    let fx = fixture();
    opt_in(&fx);
    box_with_verb(
        &fx,
        "file",
        "import codescout\ncodescout.doc.find(collection=codescout.box.key())\n",
    );
    with_usage_db(&fx);
    let out = boxed(&fx, &["l", "file"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\n{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    assert_eq!(tool_rows(&fx, "call:doc").len(), 1, "the one door call");
    assert_eq!(box_rows(&fx).len(), 1, "the one row of the box");
    assert_eq!(
        tool_rows(&fx, "call:py").len(),
        0,
        "the `py` the box starts writes no row of its own"
    );
}

#[test]
fn a_missing_verb_leaves_a_row_with_the_refusal() {
    let fx = fixture();
    box_with_verb(&fx, "file", "print('RAN file')\n");
    with_usage_db(&fx);
    let out = boxed(&fx, &["l", "nope"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stdout));
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].outcome, "error", "{:?}", rows[0]);
    let msg = rows[0].error_msg.as_deref().unwrap_or_default();
    assert!(
        msg.starts_with("exit code 2: ") && msg.contains("has no verb"),
        "{:?}",
        rows[0]
    );
    assert_eq!(
        rows[0].input,
        serde_json::json!({"key": "l", "verb": "nope", "args": []})
    );
}

#[test]
fn the_verbs_output_reaches_the_terminal_unchanged_in_both_streams() {
    let fx = fixture();
    box_with_verb(
        &fx,
        "file",
        "import sys\nsys.stdout.write('out\\npartial')\nsys.stdout.flush()\n\
         sys.stderr.buffer.write(b'err \\xff\\n')\nsys.stderr.flush()\n",
    );
    with_usage_db(&fx);
    let out = boxed(&fx, &["l", "file"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        out.stdout, b"out\npartial",
        "stdout is the verb's bytes, with the last line still unterminated"
    );
    let want: &[u8] = b"err \xff\n";
    assert!(
        out.stderr.windows(want.len()).any(|w| w == want),
        "stderr holds the verb's bytes, the invalid one included: {:?}",
        out.stderr
    );
}

// mutation: give the verb one pipe per stream even when the caller's two streams are one file, so
// the two copy threads write to the caller in whatever order they are scheduled.
#[test]
fn a_verb_that_alternates_its_streams_reaches_a_shared_pipe_in_the_order_it_wrote() {
    use std::io::Read;
    let fx = fixture();
    box_with_verb(
        &fx,
        "ordered",
        "import sys\nfor i in range(300):\n    print(f'out{i}', flush=True)\n    \
         print(f'err{i}', file=sys.stderr, flush=True)\n",
    );
    with_usage_db(&fx);
    // The caller's stdout and stderr are one pipe: `codescout box l ordered 2>&1`.
    let (mut reader, writer) = std::io::pipe().unwrap();
    let mut command = box_command(&fx, &fx.root, None, &["l", "ordered"]);
    command.stdout(writer.try_clone().unwrap()).stderr(writer);
    let mut child = command.spawn().unwrap();
    // The command holds the write end: without this the read below never sees the end.
    drop(command);
    let mut shared = String::new();
    reader.read_to_string(&mut shared).unwrap();
    assert!(child.wait().unwrap().success(), "{shared}");
    let seen: Vec<&str> = shared
        .lines()
        .filter(|l| l.starts_with("out") || l.starts_with("err"))
        .collect();
    let want: Vec<String> = (0..300)
        .flat_map(|i| [format!("out{i}"), format!("err{i}")])
        .collect();
    assert_eq!(seen, want.iter().map(String::as_str).collect::<Vec<_>>());
}

// mutation: drop the `PYTHONUNBUFFERED` the box sets for the verb, so its stdout is block-buffered again.
#[test]
fn a_verb_line_printed_without_a_flush_reaches_the_caller_before_the_verb_ends() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    use std::time::Duration;
    let fx = fixture();
    let go = fx.root.join("go");
    // The verb prints one line with no flush, then waits for the file `go` (at most 15 s) and ends.
    box_with_verb(
        &fx,
        "stream",
        &format!(
            "import os, time\nprint('first')\nfor _ in range(300):\n    if os.path.exists({go:?}):\n        break\n    time.sleep(0.05)\nprint('last')\n"
        ),
    );
    // A first run builds the Python environment, so the wait below measures the verb alone.
    std::fs::write(&go, "").unwrap();
    let warm = boxed(&fx, &["l", "stream"]);
    assert_eq!(warm.status.code(), Some(0), "{}", text(&warm.stderr));
    std::fs::remove_file(&go).unwrap();

    let mut child = box_command(&fx, &fx.root, None, &["l", "stream"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        BufReader::new(stdout).read_line(&mut line).ok();
        tx.send(line).ok();
    });
    let first = rx.recv_timeout(Duration::from_secs(10));
    // Let the verb end whatever the result was, so the test never leaves it running.
    std::fs::write(&go, "").unwrap();
    child.wait().unwrap();
    match first {
        Ok(line) => assert_eq!(line, "first\n"),
        Err(e) => panic!("no line within 10 s while the verb was still running ({e}): its stdout is block-buffered"),
    }
}

/// Runs the verb `wait` of box `l` and interrupts it. The verb prints `started`, then waits (at most
/// 20 s); on SIGTERM or SIGINT it prints `cleanup-line` and exits with 3. The signal goes out once the
/// caller has read `started`. With `group`, it is a SIGINT to the box's whole process group (what a
/// terminal's Ctrl-C does); otherwise a SIGTERM to the box process alone (what a supervisor does).
/// Returns the box's exit code (`None`: ended by a signal) and everything it wrote to stdout after
/// `started`.
fn interrupt_a_running_verb(group: bool) -> (Option<i32>, String) {
    use std::io::{BufRead, BufReader, Read};
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    let fx = fixture();
    box_with_verb(
        &fx,
        "wait",
        "import os, signal, time\n\
         def stop(signum, frame):\n    print('cleanup-line', flush=True)\n    os._exit(3)\n\
         signal.signal(signal.SIGTERM, stop)\nsignal.signal(signal.SIGINT, stop)\n\
         print('started', flush=True)\n\
         for _ in range(400):\n    time.sleep(0.05)\n",
    );
    let mut cmd = box_command(&fx, &fx.root, None, &["l", "wait"]);
    cmd.stdout(Stdio::piped()).stderr(Stdio::null());
    if group {
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().unwrap();
    let pid = child.id();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut first = String::new();
    reader.read_line(&mut first).unwrap();
    assert_eq!(first, "started\n", "the verb did not start");
    let send = if group {
        format!("kill -s INT -- -{pid}")
    } else {
        format!("kill -s TERM {pid}")
    };
    let sent = Command::new("sh").arg("-c").arg(send).status().unwrap();
    assert!(sent.success(), "the signal was not sent");
    let mut rest = String::new();
    reader.read_to_string(&mut rest).unwrap();
    (child.wait().unwrap().code(), rest)
}

// mutation: run the verb without `signals::Watch`, so the box ends at the signal.
#[test]
fn a_sigterm_to_the_box_alone_reaches_the_verb_and_its_cleanup_line_reaches_the_caller() {
    let (code, out) = interrupt_a_running_verb(false);
    assert!(
        out.contains("cleanup-line"),
        "the cleanup line was lost: {out:?}"
    );
    assert_eq!(code, Some(3), "the box passes the verb's exit code through");
}

// mutation: run the verb without `signals::Watch`, so the box ends at the signal.
#[test]
fn a_ctrl_c_to_the_whole_group_lets_the_verb_end_and_its_cleanup_line_reaches_the_caller() {
    let (code, out) = interrupt_a_running_verb(true);
    assert!(
        out.contains("cleanup-line"),
        "the cleanup line was lost: {out:?}"
    );
    assert_eq!(code, Some(3), "the box passes the verb's exit code through");
}

#[test]
fn a_box_failed_record_does_not_change_the_run() {
    let fx = fixture();
    box_with_verb(&fx, "file", "print('RAN file')\nraise SystemExit(3)\n");
    // An empty file is a `usage.db` that has no table: the insert fails.
    std::fs::write(fx.root.join(".codescout/usage.db"), "").unwrap();
    let out = boxed(&fx, &["l", "file"]);
    assert_eq!(out.status.code(), Some(3), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "RAN file\n");
}

#[test]
fn a_long_body_argument_is_cut_in_the_row() {
    let fx = fixture();
    box_with_verb(&fx, "file", "import sys\nprint(len(sys.argv[2]))\n");
    with_usage_db(&fx);
    let body = "x".repeat(50_000);
    let out = boxed(&fx, &["l", "file", "--body", &body]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "50000\n",
        "the verb received the whole body"
    );
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    let args = rows[0].input["args"].as_array().unwrap();
    assert_eq!(args[0], "--body");
    assert_eq!(
        args[1].as_str().unwrap().chars().count(),
        1001,
        "1,000 characters and the mark of the cut"
    );
}
#[test]
fn the_help_of_a_script_verb_is_a_help_row_and_its_own_flags_stay_in_a_run_row() {
    let fx = fixture();
    box_with_verb(
        &fx,
        "file",
        "\"\"\"File one.\"\"\"\nimport sys\nprint(sys.argv[1:])\n",
    );
    with_usage_db(&fx);
    // The flag the box parser takes before the verb's arguments: the box prints the verb's help.
    let out = boxed(&fx, &["l", "file", "--help"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    // The same words after an argument are the script's own, and the script runs.
    let out = boxed(&fx, &["l", "file", "x", "--help", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "['x', '--help', '--json']\n");
    let inputs: Vec<serde_json::Value> = box_rows(&fx).into_iter().map(|r| r.input).collect();
    assert_eq!(
        inputs,
        vec![
            serde_json::json!({"key": "l", "verb": "help", "args": ["file"]}),
            serde_json::json!({"key": "l", "verb": "file", "args": ["x", "--help", "--json"]}),
        ]
    );
}

#[test]
fn the_open_view_of_a_box_and_of_the_root_each_leave_a_row_with_verb_open() {
    let fx = fixture();
    box_with_verb(&fx, "note", "print('RAN note')\n");
    with_usage_db(&fx);
    let out = boxed(&fx, &["l"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let out = boxed(&fx, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let rows = box_rows(&fx);
    let inputs: Vec<&serde_json::Value> = rows.iter().map(|r| &r.input).collect();
    assert_eq!(
        inputs,
        vec![
            &serde_json::json!({"key": "l", "verb": "open", "args": []}),
            &serde_json::json!({"key": null, "verb": "open", "args": []}),
        ],
        "{rows:?}"
    );
}

#[test]
fn the_row_never_changes_the_output_and_no_usage_db_means_no_row_and_no_file() {
    let fx = fixture();
    box_with_verb(&fx, "note", "print('RAN note')\n");
    let without = boxed(&fx, &["l", "list"]);
    assert_eq!(without.status.code(), Some(0));
    let leaked: Vec<_> = std::fs::read_dir(fx.root.join(".codescout"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("usage.db"))
        .collect();
    assert!(leaked.is_empty(), "no usage.db was created: {leaked:?}");
    with_usage_db(&fx);
    let with = boxed(&fx, &["l", "list"]);
    assert_eq!(with.status.code(), without.status.code());
    assert_eq!(text(&with.stdout), text(&without.stdout));
    assert_eq!(text(&with.stderr), text(&without.stderr));
    assert_eq!(
        box_rows(&fx).len(),
        1,
        "the run with a database leaves its row"
    );
}
// ---- `codescout box new` ---------------------------------------------------------------------

/// A fixture whose `.git` is a real repository, with no `.gitignore`: the door lists the files of
/// the checkout with git to check a key, and an empty `.git` folder would let git search the parent
/// folders.
fn bare_repo_fixture() -> Fixture {
    let fx = fixture();
    std::fs::remove_dir_all(fx.root.join(".git")).unwrap();
    git(&fx.root, &["init", "-q"]);
    fx
}

/// `bare_repo_fixture` whose `.gitignore` already has the `.hidden/` line: a `box new` adds no line
/// and no note, so a test of another part of its answer reads that part alone.
fn repo_fixture() -> Fixture {
    let fx = bare_repo_fixture();
    std::fs::write(fx.root.join(".gitignore"), ".hidden/\n").unwrap();
    fx
}

#[test]
fn a_subfolder_gitignore_that_undoes_the_line_is_named_not_hidden_behind_a_promise() {
    let fx = bare_repo_fixture();
    // Opted in, with no `.hidden/` line yet: the `box new` adds it.
    opt_in_with(&fx, "/.codescout/derived.db*\n");
    std::fs::create_dir_all(fx.root.join("docs")).unwrap();
    std::fs::write(fx.root.join("docs/.gitignore"), "!.hidden/\n").unwrap();
    let out = boxed(&fx, &["new", "worklog", "one/one", "--title", "One"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(
        shown.contains("but git still does not ignore docs/boxes/one/one/.hidden/"),
        "{shown}"
    );
    assert!(!shown.contains("are never committed"), "{shown}");
}

#[test]
fn box_new_adds_the_hidden_line_and_names_gitignore_in_the_commit_line() {
    let fx = bare_repo_fixture();
    // Opted in, with no `.hidden/` line yet: the `box new` adds it.
    opt_in_with(&fx, "/.codescout/derived.db*\n");
    let first = boxed(&fx, &["new", "worklog", "one/one", "--title", "One"]);
    let shown = text(&first.stdout);
    assert_eq!(first.status.code(), Some(0), "{shown}");
    assert!(
        shown.contains(
            "note: added the line .hidden/ to .gitignore: the local files of a box are never committed"
        ),
        "{shown}"
    );
    assert!(
        shown.contains("git add docs/boxes/one/readme.md docs/boxes/one/one/readme.md .gitignore"),
        "{shown}"
    );
    // The note may warn that the commit line takes other changes of `.gitignore`: it stands above
    // that line, as the notes of attach and promote do.
    let note_at = shown.find("note: added the line .hidden/").expect(&shown);
    let commit_at = shown.find("commit it:").expect(&shown);
    assert!(note_at < commit_at, "{shown}");
    let ignore = std::fs::read_to_string(fx.root.join(".gitignore")).unwrap();
    assert_eq!(ignore, "/.codescout/derived.db*\n.hidden/\n");

    let second = boxed(&fx, &["new", "worklog", "two/two", "--title", "Two"]);
    let shown = text(&second.stdout);
    assert_eq!(second.status.code(), Some(0), "{shown}");
    assert!(!shown.contains(".gitignore"), "{shown}");
    assert_eq!(
        std::fs::read_to_string(fx.root.join(".gitignore")).unwrap(),
        ignore,
        "the line is written once"
    );
}

/// How many rows of `usage.db` have the tool `tool`.
fn rows_of(fx: &Fixture, tool: &str) -> i64 {
    let path = fx.root.join(".codescout/usage.db");
    let conn =
        rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    conn.query_row(
        "SELECT COUNT(*) FROM tool_calls WHERE tool_name = ?1",
        [tool],
        |r| r.get(0),
    )
    .unwrap()
}

#[test]
fn new_worklog_makes_a_stream_that_opens_and_checks_clean() {
    let fx = repo_fixture();
    opt_in(&fx);
    let out = boxed(
        &fx,
        &[
            "new",
            "worklog",
            "my-stream/my-stream",
            "--title",
            "My stream",
        ],
    );
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}\n{}", text(&out.stderr));
    let rel = "docs/boxes/my-stream/my-stream/readme.md";
    let box_rel = "docs/boxes/my-stream/readme.md";
    assert!(
        shown.starts_with(&format!("created {rel} from template worklog")),
        "{shown}"
    );
    assert!(
        shown.contains("open it:    codescout box my-stream\n")
            && shown.contains(&format!("commit it:  git add {box_rel} {rel}\n"))
            && shown.contains(&format!(
                "            git commit -m \"docs(trackers): the box my-stream, made from the template worklog\" -- {box_rel} {rel}\n"
            )),
        "{shown}"
    );
    let readme = std::fs::read_to_string(fx.root.join(rel)).unwrap();
    for needle in [
        "title: My stream",
        "template: worklog",
        "promoted: terminal",
        "exit_when: every entry is terminal",
        "# My stream",
        "## Entry template",
    ] {
        assert!(readme.contains(needle), "{needle:?} missing in\n{readme}");
    }
    assert!(readme.contains("lifetime: stream\n") && !readme.contains("{title}"));
    let open = boxed(&fx, &["my-stream"]);
    assert_eq!(open.status.code(), Some(0), "{}", text(&open.stdout));
    let check = boxed(&fx, &["my-stream", "check"]);
    assert_eq!(check.status.code(), Some(0), "{}", text(&check.stdout));
}

#[test]
fn box_check_accepts_a_scripts_folder_and_reports_invalid_entries() {
    let fx = repo_fixture();
    opt_in(&fx);
    let root = boxed(&fx, &["new", "runtime", "--title", "Runtime"]);
    assert_eq!(root.status.code(), Some(0), "{}", text(&root.stdout));
    let out = boxed(&fx, &["new", "worklog", "work/notes", "--title", "Notes"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));

    let collection = fx.root.join("docs/boxes/work/notes");
    let scripts = collection.join("scripts/evidence_agent_eval");
    std::fs::create_dir_all(scripts.join("fixtures/local-corpus")).unwrap();
    std::fs::write(scripts.join("acceptance.py"), "print('fixture')\n").unwrap();
    std::fs::write(
        scripts.join("fixtures/local-corpus/area.md"),
        "# Example corpus\n",
    )
    .unwrap();

    let misplaced = boxed(&fx, &["work/notes", "check"]);
    let shown = text(&misplaced.stdout);
    assert_eq!(misplaced.status.code(), Some(0), "{shown}");
    assert!(
        !shown.contains("acceptance.py") && !shown.contains("area.md"),
        "{shown}"
    );
    assert!(!shown.contains("Move helper scripts"), "{shown}");

    let files = collection.join("files/evaluation");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::rename(scripts, files.join("evidence_agent_eval")).unwrap();
    std::fs::write(
        collection.join("evaluation.md"),
        concat!(
            "---\nkind: entry\nentry_kind: win\ntitle: Evaluation\nstatus: open\n",
            "created: 2026-11-26\nstatus_since: 2026-11-26\n",
            "log:\n- '2026-11-26 open created codescout:fixture'\n---\n",
            "\n[Runner](files/evaluation/evidence_agent_eval/acceptance.py)\n",
            "\n[Corpus](files/evaluation/evidence_agent_eval/fixtures/local-corpus/area.md)\n",
        ),
    )
    .unwrap();
    for args in [&["work/notes", "check"][..], &["check"][..]] {
        let clean = boxed(&fx, args);
        assert_eq!(
            clean.status.code(),
            Some(0),
            "{args:?}: {}\n{}",
            text(&clean.stdout),
            text(&clean.stderr)
        );
    }

    std::fs::write(collection.join("broken.md"), "# Missing entry metadata\n").unwrap();
    let broken = boxed(&fx, &["work/notes", "check"]);
    let shown = text(&broken.stdout);
    assert_eq!(broken.status.code(), Some(1), "{shown}");
    assert!(
        shown.contains("broken.md") && shown.contains("required field `entry_kind` is missing"),
        "{shown}"
    );
    assert!(
        !shown.contains("Move helper scripts and fixtures"),
        "{shown}"
    );
}

#[test]
fn new_issues_makes_a_ledger_that_opens_lists_and_checks_clean_with_a_zombie_entry() {
    let fx = repo_fixture();
    opt_in(&fx);
    let out = boxed(&fx, &["new", "issues", "bugs/bugs", "--title", "Bugs"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}\n{}", text(&out.stderr));
    let rel = "docs/boxes/bugs/bugs/readme.md";
    assert!(
        shown.starts_with(&format!("created {rel} from template issues")),
        "{shown}"
    );
    let readme = std::fs::read_to_string(fx.root.join(rel)).unwrap();
    for needle in [
        "title: Bugs",
        "template: issues",
        "type: bug",
        "# Bugs",
        "## Entry template",
    ] {
        assert!(readme.contains(needle), "{needle:?} missing in\n{readme}");
    }
    assert!(readme.contains("lifetime: ledger\n") && !readme.contains("{title}"));
    // A zombie entry, which is class `open`, needs no `revisit_by`.
    let entry = "docs/boxes/bugs/bugs/2026-11-22-a-zombie.md";
    std::fs::write(
        fx.root.join(entry),
        "---\nkind: entry\nentry_kind: bug\ntitle: A zombie\nstatus: zombie\nstatus_since: 2026-11-22\ncreated: 2026-11-22\nlast_observed: 2026-11-20\n---\n\n**Summary:** not seen again.\n",
    )
    .unwrap();
    let open = boxed(&fx, &["bugs"]);
    assert_eq!(open.status.code(), Some(0), "{}", text(&open.stdout));
    let list = boxed(&fx, &["bugs", "list"]);
    assert_eq!(list.status.code(), Some(0), "{}", text(&list.stdout));
    assert!(
        text(&list.stdout).contains("zombie"),
        "{}",
        text(&list.stdout)
    );
    let check = boxed(&fx, &["bugs", "check"]);
    assert_eq!(check.status.code(), Some(0), "{}", text(&check.stdout));
}

/// Each preset that names a type makes a collection that files an entry with a title and no more
/// than its type requires, takes a natural verb of the type, and checks clean.
// mutation: give a preset a key its `add` refuses, spell a type key in it, or name another type.
#[test]
fn every_typed_preset_makes_a_collection_that_files_with_a_title_and_takes_its_verbs() {
    let fx = repo_fixture();
    opt_in(&fx);
    let ok = |args: &[&str]| -> String {
        let out = boxed(&fx, args);
        let shown = text(&out.stdout);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{args:?}: {shown}{}",
            text(&out.stderr)
        );
        shown
    };
    struct Preset {
        name: &'static str,
        type_name: &'static str,
        /// The kind of an `add` that names none.
        kind: &'static str,
        /// What `add` needs beside the title.
        required: &'static [&'static str],
        /// A natural verb of the type, and what follows the entry.
        verb: &'static str,
        after: &'static [&'static str],
        status: &'static str,
    }
    let presets = [
        Preset {
            name: "issues",
            type_name: "bug",
            kind: "bug",
            required: &["--severity", "med"],
            verb: "fix",
            after: &[],
            status: "fixed",
        },
        Preset {
            name: "adr",
            type_name: "decision",
            kind: "decision",
            required: &[],
            verb: "drop",
            after: &[],
            status: "dropped",
        },
        Preset {
            name: "laws",
            type_name: "law",
            kind: "law",
            required: &[],
            verb: "enforce",
            after: &[r#"{"fields":{"revisit_by":"2999-01-01"}}"#],
            status: "in-force",
        },
        Preset {
            name: "residuals",
            type_name: "task",
            kind: "task",
            required: &[],
            verb: "done",
            after: &[],
            status: "done",
        },
    ];
    for Preset {
        name: preset,
        type_name,
        kind,
        required,
        verb,
        after,
        status,
    } in presets
    {
        let target = format!("work/{preset}-items");
        ok(&["new", preset, &target, "--title", "Items"]);
        let readme =
            std::fs::read_to_string(fx.root.join(format!("docs/boxes/{target}/readme.md")))
                .unwrap();
        assert!(
            readme.contains(&format!("\ntype: {type_name}\n"))
                && readme.contains(&format!("\ntemplate: {preset}\n")),
            "{preset}: {readme}"
        );
        assert!(
            !readme.contains("\nstatuses:") && !readme.contains("\nentry_kinds:"),
            "{preset}: {readme}"
        );
        let title = format!("A first entry of {preset}");
        let add = [&[&target, "add", "--title", &title], required].concat();
        let key = ok(&add).lines().next().unwrap().to_string();
        let path = fx.root.join(format!("docs/boxes/{target}/{key}.md"));
        let entry = std::fs::read_to_string(&path).unwrap();
        assert!(
            entry.contains(&format!("\nentry_kind: {kind}\n")),
            "{preset}: {entry}"
        );
        let card = ok(&[&target]);
        assert!(
            card.contains(&format!("\ntype: {type_name} (verbs: ")),
            "{preset}: {card}"
        );
        let call = [&[target.as_str(), verb, &key], after].concat();
        ok(&call);
        // A terminal entry may have moved to the archive of its collection.
        let found = ok(&[&target, "show", &key]);
        assert!(found.contains(status), "{preset}: {found}");
        ok(&[&target, "check"]);
    }
}

/// A second live bug, or a friction, anchored at a file that a live bug holds is filed beside it and
/// names it as related; a second decision or law at a file that one holds is refused.
// mutation: take `shared_anchor_kinds` out of the bug type, or give it to the decision or law type.
#[test]
fn bugs_and_frictions_share_an_anchor_where_decisions_and_laws_do_not() {
    let fx = repo_fixture();
    opt_in(&fx);
    std::fs::create_dir_all(fx.root.join("src")).unwrap();
    std::fs::write(fx.root.join("src/a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(fx.root.join("src/b.rs"), "fn b() {}\n").unwrap();
    commit_all(&fx);
    // The `add` of a committed `commit: new-entries` collection commits its entry.
    git(&fx.root, &["config", "user.name", "t"]);
    git(&fx.root, &["config", "user.email", "t@example.com"]);
    for (preset, target) in [
        ("issues", "work/bugs"),
        ("adr", "work/adr"),
        ("laws", "work/laws"),
    ] {
        let out = boxed(&fx, &["new", preset, target, "--title", "T"]);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    }
    commit_all(&fx);
    // `add` anchored at `anchor`: the exit code and the answer.
    let add_at = |target: &str, anchor: &str, more: &[&str]| -> (Option<i32>, String) {
        let args = [&[target, "add", "--anchor", anchor], more].concat();
        let out = boxed(&fx, &args);
        (out.status.code(), text(&out.stdout))
    };
    let filed_at = |target: &str, anchor: &str, more: &[&str]| -> (String, String) {
        let (code, shown) = add_at(target, anchor, more);
        assert_eq!(code, Some(0), "{more:?}: {shown}");
        (shown.lines().next().unwrap().to_string(), shown)
    };
    let filed = |target: &str, more: &[&str]| filed_at(target, "src/a.rs", more);

    // With a body: `check` reports an open entry that still holds the entry template.
    let body = body_file(&fx, "It broke.\n");
    let bug = |title: &'static str| {
        [
            "--severity",
            "med",
            "--title",
            title,
            "--text",
            "body",
            &body,
        ]
    };
    let (first, _) = filed("work/bugs", &bug("Parser drops trailing commas"));
    let (second, shown) = filed("work/bugs", &bug("Window never repaints"));
    assert!(
        shown.contains(&format!("related: {first} [anchor]")),
        "{shown}"
    );
    let friction = [
        &bug("Flag order surprises callers")[..],
        &["--kind", "friction"],
    ]
    .concat();
    let (third, shown) = filed("work/bugs", &friction);
    for held in [&first, &second] {
        assert!(shown.contains(&format!("{held} [anchor]")), "{shown}");
    }
    let entry =
        std::fs::read_to_string(fx.root.join(format!("docs/boxes/work/bugs/{third}.md"))).unwrap();
    assert!(
        entry.contains("\nentry_kind: friction\n") && entry.contains("\n- src/a.rs sha256:"),
        "{entry}"
    );

    for (target, anchor) in [("work/adr", "src/a.rs"), ("work/laws", "src/b.rs")] {
        let (held, _) = filed_at(target, anchor, &["--title", "Parser keeps trailing commas"]);
        let (code, shown) = add_at(target, anchor, &["--title", "Window repaints on resize"]);
        assert_eq!(code, Some(2), "{target}: {shown}");
        assert!(
            shown.contains("a live entry holds the same anchor") && shown.contains(&held),
            "{target}: {shown}"
        );
    }
    // Cross-box judged clash: `work/laws` attempting to anchor `src/a.rs` (already held in force by `work/adr`) is also refused.
    let (cross_code, cross_shown) = add_at("work/laws", "src/a.rs", &["--title", "Cross law on a"]);
    assert_eq!(cross_code, Some(2), "{cross_shown}");
    assert!(
        cross_shown.contains("a live entry holds the same anchor")
            && cross_shown.contains("work/adr"),
        "{cross_shown}"
    );
    let check = boxed(&fx, &["work/bugs", "check"]);
    assert_eq!(check.status.code(), Some(0), "{}", text(&check.stdout));
}

/// A readme that names the template `template` and declares its keys itself, the shape of a box made
/// before the templates named types. Its body is long enough that any inherited text passes the size
/// from which an open and a `check` name the size of the readme. `template` empty: no template line.
fn untyped_readme(template: &str) -> String {
    let names = if template.is_empty() {
        String::new()
    } else {
        format!("template: {template}\ntemplate_version: 1\n")
    };
    format!(
        "---\nkind: collection\ntitle: Patterns\nlifetime: ledger\nentry_kinds: [decision, proposal]\n\
         statuses: {{proposed: deferred, accepted: open, adopted: terminal, superseded: terminal, dropped: terminal}}\n\
         initial_status: accepted\n{names}---\n# Patterns\n\n{}\n",
        "A line of the rules of this box, kept here.\n".repeat(58)
    )
}

/// A template that names a type teaches the verbs of that type: a box that declares its keys itself
/// has none of them, so it is served as written, and `check` says nothing about the template.
// mutation: inherit every template again, or report a template that is not inherited as missing.
#[test]
fn a_box_with_no_type_inherits_nothing_from_a_preset_that_names_one() {
    for (preset, taught) in [
        ("adr", "adopt <entry>"),
        ("laws", "enforce <entry>"),
        ("residuals", "take <entry>"),
    ] {
        let fx = fixture();
        collection_at(&fx, "work/items", &untyped_readme(preset));
        collection_at(&fx, "work/plain", &untyped_readme(""));
        opt_in(&fx);
        let opened = text(&boxed(&fx, &["work/items"]).stdout);
        assert!(opened.contains("# Patterns"), "{preset}: {opened}");
        for absent in [taught, "## How an entry lives", "of 3000 bytes"] {
            assert!(!opened.contains(absent), "{preset}: {absent:?}: {opened}");
        }
        // `check` answers as it does for the same box with no template line, and adds the note
        // that the template is not inherited: a note is no finding, so the exit code is the same.
        let check = |address: &str| {
            let out = boxed(&fx, &[address, "check"]);
            (
                out.status.code(),
                text(&out.stdout).replace(address, "<box>"),
            )
        };
        let (code, answer) = check("work/items");
        let (plain_code, plain) = check("work/plain");
        assert_eq!(code, plain_code, "{preset}");
        let note = answer
            .strip_prefix(&plain)
            .unwrap_or_else(|| panic!("{preset}: {answer}"));
        assert!(
            note.starts_with(&format!("notes (1):\n- template {preset} names type"))
                && note.ends_with(" does not hold; its sections are not inherited\n"),
            "{preset}: {note}"
        );
    }
}

/// The two boxes that do inherit a built-in: one made from a preset that names a type, and one that
/// names `issues`, typed or not.
#[test]
fn a_box_made_from_a_preset_and_a_box_that_names_issues_still_inherit() {
    let fx = repo_fixture();
    opt_in(&fx);
    let out = boxed(&fx, &["new", "adr", "work/adr", "--title", "Decisions"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let readme = std::fs::read_to_string(fx.root.join("docs/boxes/work/adr/readme.md")).unwrap();
    assert!(!readme.contains("## How an entry lives"), "{readme}");
    let opened = text(&boxed(&fx, &["work/adr"]).stdout);
    assert!(
        opened.contains("## How an entry lives") && opened.contains("adopt <entry>"),
        "{opened}"
    );
    collection_at(&fx, "work/items", &untyped_readme("issues"));
    let opened = text(&boxed(&fx, &["work/items"]).stdout);
    assert!(opened.contains("## When to open a bug"), "{opened}");
}

/// A repository template follows the rule of its own keys, `issues` too: one that names types is
/// inherited by a box that holds each of them.
// mutation: make the exception of the built-in `issues` an exception of the name, or inherit when
// the box holds only one of the template's types.
#[test]
fn a_repository_template_that_names_types_is_inherited_only_by_a_box_that_holds_them() {
    let template = |types: &str| {
        format!("---\nlifetime: ledger\nsummary: s\n{types}\n---\n\n# {{title}}\n\n## Rules of the type\n\nMine.\n")
    };
    let typed_box = |types: &str, template: &str| {
        format!("---\ntitle: B\nlifetime: ledger\n{types}\ntemplate: {template}\n---\nBody.\n")
    };
    let fx = fixture();
    for (name, types) in [("issues", "type: bug"), ("both", "types: [bug, task]")] {
        let dir = fx.root.join(format!(".codescout/box/templates/{name}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("readme.md"), template(types)).unwrap();
    }
    for (address, readme, inherits) in [
        ("work/untyped", untyped_readme("issues"), false),
        ("work/bugs", typed_box("type: bug", "issues"), true),
        ("work/one", typed_box("type: bug", "both"), false),
        ("work/each", typed_box("types: [task, bug]", "both"), true),
    ] {
        collection_at(&fx, address, &readme);
        let out = boxed(&fx, &[address]);
        let opened = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{address}: {opened}");
        assert_eq!(
            opened.contains("## Rules of the type"),
            inherits,
            "{address}: {opened}"
        );
    }
}

/// `add --<field> V` sets a declared field, in the form `list --<field> V` filters on.
#[test]
fn add_takes_a_declared_field_as_a_flag() {
    let fx = repo_fixture();
    opt_in(&fx);
    for args in [
        &["new", "issues", "work/bugs", "--title", "B"][..],
        &["new", "worklog", "work/notes", "--title", "N"],
    ] {
        let out = boxed(&fx, args);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    }
    // The answer and the entry file of one `add` that must file.
    let filed = |args: &[&str]| -> (String, String) {
        let out = boxed(&fx, args);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {shown}");
        let key = shown.lines().next().unwrap().to_string();
        let path = fx.root.join(format!("docs/boxes/work/bugs/{key}.md"));
        (shown, std::fs::read_to_string(path).unwrap())
    };

    let (shown, entry) = filed(&[
        "work/bugs",
        "add",
        "--title",
        "Spaced form",
        "--severity",
        "high",
    ]);
    assert!(entry.contains("severity: high\n"), "{entry}");
    assert!(!shown.contains("ignored"), "{shown}");

    let (_, entry) = filed(&[
        "work/bugs",
        "add",
        "--title",
        "Joined form",
        "--Severity=low",
    ]);
    assert!(entry.contains("severity: low\n"), "{entry}");

    // A box of several collections: the field is read before the kind routes the entry.
    let (_, entry) = filed(&[
        "work",
        "add",
        "--kind",
        "bug",
        "--severity",
        "med",
        "--title",
        "Routed by kind",
    ]);
    assert!(entry.contains("severity: med\n"), "{entry}");

    // A list field takes one element per flag; another field keeps the last, and says so.
    let (shown, entry) = filed(&[
        "work/bugs",
        "add",
        "--title",
        "Repeated",
        "--related",
        "a",
        "--related",
        "b",
        "--severity",
        "low",
        "--severity",
        "high",
    ]);
    assert!(entry.contains("related:\n- a\n- b\n"), "{entry}");
    assert!(entry.contains("severity: high\n"), "{entry}");
    assert!(
        shown.contains("`--severity` was given twice; used the last, high, and not low"),
        "{shown}"
    );

    let twice = boxed(
        &fx,
        &[
            "work/bugs",
            "add",
            r#"{"title":"Both ways","fields":{"severity":"low"}}"#,
            "--severity",
            "high",
        ],
    );
    let shown = text(&twice.stdout);
    assert_eq!(twice.status.code(), Some(2), "{shown}");
    assert!(
        shown.contains("`--severity` and the JSON input both give the severity; give it once"),
        "{shown}"
    );

    // A flag that names no field stays ignored, and the note names the fields there are.
    let typo = boxed(
        &fx,
        &["work/bugs", "add", "--title", "Typo", "--sevrity", "high"],
    );
    let shown = text(&typo.stdout);
    assert_eq!(typo.status.code(), Some(2), "{shown}");
    assert!(shown.contains("ignored --sevrity high"), "{shown}");
    assert!(shown.contains("--severity"), "{shown}");
}

#[test]
fn box_new_runtime_makes_the_root_ledger() {
    let fx = repo_fixture();
    opt_in(&fx);
    let out = boxed(&fx, &["new", "runtime", "--title", "Runtime"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}\n{}", text(&out.stderr));
    let readme = std::fs::read_to_string(fx.root.join("docs/boxes/runtime/runtime/readme.md"))
        .unwrap_or_else(|e| panic!("the readme is written: {e}\n{shown}"));
    for needle in ["candidate_min: 5", "template: runtime", "topics:"] {
        assert!(readme.contains(needle), "{needle:?} missing in\n{readme}");
    }
    let check = boxed(&fx, &["runtime", "check"]);
    assert_eq!(check.status.code(), Some(0), "{}", text(&check.stdout));
}

/// The frontmatter of the markdown file at `rel` of the fixture, parsed.
fn front_of(fx: &Fixture, rel: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(fx.root.join(rel))
        .unwrap_or_else(|e| panic!("{rel} is not there: {e}"));
    let front = text
        .strip_prefix("---\n")
        .and_then(|t| t.split_once("\n---\n"))
        .unwrap_or_else(|| panic!("{rel} has no frontmatter:\n{text}"))
        .0;
    serde_yml::from_str(front).unwrap()
}

/// An address makes the collection in that box, and the box with its readme when it is missing:
/// the box readme goes through the door, the answer says so in one line, and the commit line names
/// both readmes.
// mutation: write no box readme; write it with another title or kind; leave it out of the commit
// line or the answer.
#[test]
fn new_with_an_address_makes_the_box_too() {
    let fx = repo_fixture();
    opt_in(&fx);
    let out = boxed(&fx, &["new", "worklog", "work/notes", "--title", "Notes"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}\n{}", text(&out.stderr));
    let box_readme = "docs/boxes/work/readme.md";
    let rel = "docs/boxes/work/notes/readme.md";
    let made = front_of(&fx, box_readme);
    assert_eq!(made["kind"], "box", "{made}");
    assert_eq!(made["title"], "Work", "{made}");
    assert_eq!(front_of(&fx, rel)["lifetime"], "stream");
    assert!(
        shown.starts_with(&format!("created {rel} from template worklog\n")),
        "{shown}"
    );
    assert!(
        shown.contains(
            "made the box work (title \"Work\"); change its title in docs/boxes/work/readme.md\n"
        ),
        "{shown}"
    );
    assert!(
        shown.contains("open it:    codescout box work/notes\n"),
        "{shown}"
    );
    assert_eq!(
        printed_add(&shown),
        ["git", "add", box_readme, rel],
        "{shown}"
    );
    assert!(
        shown.contains(&format!(" -- {box_readme} {rel}\n")),
        "{shown}"
    );
    // The box and the collection open, and the box checks clean.
    for target in ["work", "work/notes"] {
        let open = boxed(&fx, &[target]);
        assert_eq!(
            open.status.code(),
            Some(0),
            "{target}: {}",
            text(&open.stdout)
        );
    }
    let check = boxed(&fx, &["work", "check"]);
    assert_eq!(check.status.code(), Some(0), "{}", text(&check.stdout));
}

/// A bare name with a template that names no default box is the box and the collection:
/// `docs/boxes/<name>/<name>/readme.md`, and the box readme of `<name>`.
#[test]
fn new_with_a_bare_name_makes_a_box_of_one() {
    let fx = repo_fixture();
    opt_in(&fx);
    let notes = fx.root.join(".codescout/box/templates/notes");
    std::fs::create_dir_all(&notes).unwrap();
    std::fs::write(notes.join("readme.md"), NO_BOX_README).unwrap();
    let out = boxed(&fx, &["new", "notes", "thing", "--title", "My notes"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}\n{}", text(&out.stderr));
    assert!(fx.root.join("docs/boxes/thing/thing/readme.md").is_file());
    assert_eq!(
        front_of(&fx, "docs/boxes/thing/readme.md")["title"],
        "Thing"
    );
    assert!(
        shown.contains(
            "made the box thing (title \"Thing\"); change its title in docs/boxes/thing/readme.md\n"
        ),
        "{shown}"
    );
    assert!(
        shown.contains("open it:    codescout box thing\n"),
        "{shown}"
    );
    let check = boxed(&fx, &["thing", "check"]);
    assert_eq!(check.status.code(), Some(0), "{}", text(&check.stdout));
}

/// `box new adr` with no key files in the default box of the template, and the answer says where in
/// one note line, with the commit line of the two readmes.
// mutation: drop the note, or the default box or collection of the built-in adr.
#[test]
fn box_new_adr_makes_knowledge_adr_and_says_so() {
    let fx = repo_fixture();
    opt_in(&fx);
    let out = boxed(&fx, &["new", "adr", "--title", "Decisions"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}\n{}", text(&out.stderr));
    let rel = "docs/boxes/knowledge/adr/readme.md";
    assert!(fx.root.join(rel).is_file(), "{shown}");
    let notes: Vec<&str> = shown.lines().filter(|l| l.starts_with("note: ")).collect();
    assert_eq!(
        notes,
        ["note: the template adr files in knowledge: made knowledge/adr"],
        "{shown}"
    );
    assert_eq!(
        printed_add(&shown),
        ["git", "add", "docs/boxes/knowledge/readme.md", rel],
        "{shown}"
    );
}

/// A box that has its readme keeps it byte for byte: no box line, and the commit line names the new
/// collection alone.
// mutation: rewrite the box readme of an existing box, or name it in the answer.
#[test]
fn new_into_an_existing_box_keeps_its_readme() {
    let fx = repo_fixture();
    opt_in(&fx);
    let box_readme = fx.root.join("docs/boxes/work/readme.md");
    std::fs::create_dir_all(box_readme.parent().unwrap()).unwrap();
    let mine = "---\nkind: box\ntitle: Our work\nsummary: What we do.\n---\n\nThe body.\n";
    std::fs::write(&box_readme, mine).unwrap();
    let out = boxed(&fx, &["new", "worklog", "work/log", "--title", "Log"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}\n{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(&box_readme).unwrap(), mine);
    assert!(!shown.contains("made the box"), "{shown}");
    assert_eq!(
        printed_add(&shown),
        ["git", "add", "docs/boxes/work/log/readme.md"],
        "{shown}"
    );
}

/// A bare collection name that another box holds already is allowed (an address is unique), and the
/// answer says in one line that the bare name now names two collections.
#[test]
fn new_of_a_collection_name_another_box_holds_says_so() {
    let fx = repo_fixture();
    opt_in(&fx);
    let first = boxed(&fx, &["new", "worklog", "work/notes", "--title", "N"]);
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stdout));
    let out = boxed(&fx, &["new", "worklog", "notes/notes", "--title", "N"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    let notes: Vec<&str> = shown.lines().filter(|l| l.starts_with("note: ")).collect();
    assert_eq!(
        notes,
        ["note: work/notes holds the collection name notes too; where a bare name is read, write the address notes/notes"],
        "{shown}"
    );
    // A collection name no other box holds has no such note.
    let out = boxed(&fx, &["new", "worklog", "work/log", "--title", "L"]);
    assert!(
        !text(&out.stdout).contains("note: "),
        "{}",
        text(&out.stdout)
    );
}

/// When the box `runtime` holds the collection name, the note says the bare name goes there, whether
/// `runtime` is the new holder or the old one.
#[test]
fn new_of_a_collection_name_the_runtime_box_holds_says_the_bare_name_goes_there() {
    let fx = repo_fixture();
    opt_in(&fx);
    let first = boxed(&fx, &["new", "worklog", "work/probes", "--title", "W"]);
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stdout));
    let out = boxed(&fx, &["new", "worklog", "runtime/probes", "--title", "R"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    let notes: Vec<&str> = shown.lines().filter(|l| l.starts_with("note: ")).collect();
    assert_eq!(
        notes,
        ["note: work/probes holds the collection name probes too; the bare name goes to runtime/probes"],
        "{shown}"
    );
    // A third holder: the bare name still goes to `runtime`, and the note names the others.
    let out = boxed(&fx, &["new", "worklog", "quality/probes", "--title", "Q"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(
        shown.contains("the bare name goes to runtime/probes"),
        "{shown}"
    );
}

/// Every refusal of the collection that reads only (a readme key another document holds, a readme
/// key another collection's readme holds, a schema problem) comes before the first write: exit 2,
/// and no box readme, no bundle file and no door call (so no catalog row).
// mutation: write the box readme or copy the bundle before the door's checks of the collection.
#[test]
fn a_collection_the_door_would_refuse_is_refused_before_anything_is_written() {
    let fx = repo_fixture();
    opt_in(&fx);
    with_skeleton(&fx);
    with_usage_db(&fx);
    // `a-b/c` takes the readme key `a-b-c`, the key `a/b-c` would take too.
    let first = boxed(&fx, &["new", "worklog", "a-b/c", "--title", "C"]);
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stdout));
    let doors = rows_of(&fx, "call:doc");
    assert_eq!(
        doors, 2,
        "the first make called the door twice (box, collection)"
    );
    // A document that holds the collection readme's key `work-notes`.
    std::fs::create_dir_all(fx.root.join("docs/notes")).unwrap();
    std::fs::write(fx.root.join("docs/notes/work-notes.md"), "# Held\n").unwrap();
    for (args, needle, box_dir) in [
        (
            &["new", "worklog", "work/notes", "--title", "N"][..],
            "docs/notes/work-notes.md",
            "docs/boxes/work",
        ),
        (
            &["new", "worklog", "a/b-c", "--title", "N"][..],
            "which a-b/c already holds",
            "docs/boxes/a",
        ),
        (
            &[
                "new",
                "worklog",
                "other/log",
                "--title",
                "N",
                "--owner",
                " ",
            ][..],
            "owner",
            "docs/boxes/other",
        ),
    ] {
        let out = boxed(&fx, args);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {shown}");
        assert!(
            shown.starts_with("NOT DONE — ")
                && shown.lines().count() == 1
                && shown.contains(needle)
                && !shown.contains("was written"),
            "{args:?}: {shown}"
        );
        assert!(!fx.root.join(box_dir).exists(), "{args:?}: {shown}");
    }
    assert_eq!(
        rows_of(&fx, "call:doc"),
        doors,
        "no door call, no catalog row"
    );
    // A bundle with verbs: the clash is found before the copy.
    let (_tmp, bundle) = recon_bundle();
    std::fs::write(fx.root.join("docs/notes/recon-recon.md"), "# Held\n").unwrap();
    let out = new_recon(&fx, &bundle);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stdout));
    assert!(!fx.root.join("docs/boxes/recon").exists());
    assert_eq!(rows_of(&fx, "call:doc"), doors);
}

/// The second-holder note in the other order: the box of one first, then an address in another box.
#[test]
fn new_of_an_address_whose_collection_name_a_box_of_one_holds_says_so() {
    let fx = repo_fixture();
    opt_in(&fx);
    let first = boxed(&fx, &["new", "worklog", "notes/notes", "--title", "N"]);
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stdout));
    let out = boxed(&fx, &["new", "worklog", "work/notes", "--title", "N"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    let notes: Vec<&str> = shown.lines().filter(|l| l.starts_with("note: ")).collect();
    assert_eq!(
        notes,
        ["note: notes/notes holds the collection name notes too; where a bare name is read, write the address work/notes"],
        "{shown}"
    );
}

/// A box key equal to the readme key of an existing collection (`a-b` while `a/b` exists, whose
/// readme key is `a-b`) is refused by the door's key check of the box readme: exit 2, nothing written.
#[test]
fn new_of_a_box_whose_key_a_collection_readme_holds_is_refused() {
    let fx = repo_fixture();
    opt_in(&fx);
    let first = boxed(&fx, &["new", "worklog", "a/b", "--title", "B"]);
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stdout));
    let out = boxed(&fx, &["new", "worklog", "a-b/c", "--title", "C"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with("NOT DONE — ") && shown.contains("docs/boxes/a/b/readme.md"),
        "{shown}"
    );
    assert!(!fx.root.join("docs/boxes/a-b").exists());
}

/// A reserved word is no collection name either: `box check` would report it unreachable.
#[test]
fn new_refuses_a_reserved_collection_name() {
    let fx = repo_fixture();
    for (name, needle) in [
        (
            "new",
            "the collection name \"new\" is reserved (at, batched,",
        ),
        (
            "list",
            "the collection name \"list\" is reserved (a core verb name:",
        ),
    ] {
        let target = format!("work/{name}");
        let out = boxed(&fx, &["new", "worklog", &target, "--title", "T"]);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{target}: {shown}");
        assert!(
            shown.starts_with(&format!("NOT DONE — {needle}"))
                && shown.trim_end().ends_with("; give another name"),
            "{target}: {shown}"
        );
    }
    assert!(!fx.root.join("docs/boxes").exists());
}

/// After a make of an ordinary address, the root `box check` finds no root problem: what `box new`
/// makes, `box check` accepts.
#[test]
fn the_root_check_finds_no_problem_after_a_make() {
    let fx = repo_fixture();
    opt_in(&fx);
    for args in [
        &["new", "runtime", "--title", "Runtime"][..],
        &["new", "worklog", "work/notes", "--title", "N"],
        &["new", "issues", "work/bugs", "--title", "B"],
    ] {
        let out = boxed(&fx, args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{args:?}: {}",
            text(&out.stdout)
        );
    }
    let out = boxed(&fx, &["check", "--json"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    let v: serde_json::Value = serde_json::from_str(&stdout).expect(&stdout);
    assert_eq!(v["root_problems"], serde_json::json!([]), "{v}");
}

/// A new box may not take the name of a root verb, which it would hide; an existing box keeps it.
#[test]
fn new_refuses_a_box_named_like_a_root_verb() {
    let fx = repo_fixture();
    let scripts = fx.root.join("docs/boxes/scripts");
    std::fs::create_dir_all(&scripts).unwrap();
    std::fs::write(scripts.join("tally.py"), "print('x')\n").unwrap();
    for target in ["tally/tally", "tally/notes"] {
        let out = boxed(&fx, &["new", "worklog", target, "--title", "T"]);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{target}: {shown}");
        assert!(
            shown.starts_with("NOT DONE — the box name \"tally\" is the root verb docs/boxes/scripts/tally.py; give another name"),
            "{target}: {shown}"
        );
    }
    // A collection named like a root verb hides it too (`codescout box tally` would name it).
    let out = boxed(&fx, &["new", "worklog", "work/tally", "--title", "T"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with("NOT DONE — the collection name \"tally\" is the root verb docs/boxes/scripts/tally.py; give another name"),
        "{shown}"
    );
    assert!(
        !fx.root.join("docs/boxes/tally").exists() && !fx.root.join("docs/boxes/work").exists()
    );
}

#[test]
fn a_second_new_with_the_same_key_is_refused_and_changes_nothing() {
    let fx = repo_fixture();
    opt_in(&fx);
    assert_eq!(
        boxed(&fx, &["new", "worklog", "s/s", "--title", "One"])
            .status
            .code(),
        Some(0)
    );
    let path = fx.root.join("docs/boxes/s/s/readme.md");
    let before = std::fs::read(&path).unwrap();
    let out = boxed(&fx, &["new", "worklog", "s/s", "--title", "Two"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(shown.starts_with("NOT DONE — "), "{shown}");
    assert_eq!(shown.lines().count(), 1, "{shown}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn new_refuses_on_one_line_and_writes_nothing() {
    let fx = repo_fixture();
    // Each needle is the text of the refusal that `new` writes itself, or the door's own words.
    for (args, needle) in [
        (
            &["new", "nope", "k", "--title", "T"][..],
            "no template named \"nope\"; the templates are: adr, constitution, issues, laws, memory, residuals, rulings, runtime, scratch, worklog",
        ),
        (&["new", "worklog", "--owner", "me"][..], "--title is required"),
        (
            &["new", "worklog", "--title", "T"][..],
            "the template worklog needs a key",
        ),
        (
            &["new", "worklog", "new/new", "--title", "T"][..],
            "the box name \"new\" is reserved (at, batched, changes, decisions, flush, graph, help, merge-entry, migrate, mv, new, relayout, scratch, scripts, target, timeline)",
        ),
        (
            &["new", "worklog", "help/help", "--title", "T"][..],
            "the box name \"help\" is reserved (at, batched, changes, decisions, flush, graph, help, merge-entry, migrate, mv, new, relayout, scratch, scripts, target, timeline)",
        ),
        (
            &["new", "worklog", "scratch/scratch", "--title", "T"][..],
            "the box name \"scratch\" is reserved (at, batched, changes, decisions, flush, graph, help, merge-entry, migrate, mv, new, relayout, scratch, scripts, target, timeline)",
        ),
        (
            &["new", "worklog", "Bad_Key", "--title", "T"][..],
            "\"Bad_Key\" is not a key",
        ),
        (
            &["new", "worklog", "k", "--title", "two\nlines"][..],
            "has a line break",
        ),
    ] {
        let out = boxed(&fx, args);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {shown}");
        assert!(
            shown.starts_with("NOT DONE — ")
                && shown.lines().count() == 1
                && shown.contains(needle),
            "{args:?}: {shown}"
        );
    }
    assert!(!fx.root.join("docs/boxes").exists());
}

#[test]
fn a_repository_singleton_template_takes_only_its_own_name_and_no_exit_when() {
    let fx = repo_fixture();
    singleton_notes_template(&fx);
    let other = boxed(&fx, &["new", "notes", "other", "--title", "N"]);
    assert_eq!(other.status.code(), Some(2), "{}", text(&other.stdout));
    assert!(
        text(&other.stdout).contains("notes"),
        "{}",
        text(&other.stdout)
    );
    let with_exit = boxed(&fx, &["new", "notes", "--title", "N", "--exit-when", "x"]);
    assert_eq!(
        with_exit.status.code(),
        Some(2),
        "{}",
        text(&with_exit.stdout)
    );
    assert!(
        text(&with_exit.stdout).contains("ledger"),
        "{}",
        text(&with_exit.stdout)
    );
    assert!(!fx.root.join("docs/boxes").exists());
}

/// The gate side: `codescout key-gate` (in process, over the index of the fixture) reports no key
/// problem for the repository after the make, and reports the clash when the exclusion is not in
/// the index. The door and the gate read one rule.
#[test]
fn a_repository_singleton_template_makes_its_one_ledger() {
    let fx = repo_fixture();
    opt_in(&fx);
    singleton_notes_template(&fx);
    std::fs::write(
        fx.root.join(".codescout/key-space.toml"),
        "exclude = [\".codescout/box/templates\"]\n",
    )
    .unwrap();
    let made = boxed(&fx, &["new", "notes", "--title", "N"]);
    assert_eq!(made.status.code(), Some(0), "{}", text(&made.stdout));
    assert!(fx.root.join("docs/boxes/notes/notes/readme.md").is_file());

    let gate = |fx: &Fixture| {
        git(&fx.root, &["add", "-A"]);
        let args = codescout::cli::key_gate::KeyGateArgs {
            project: Some(fx.root.clone()),
            staged: false,
            json: false,
        };
        codescout::cli::key_gate::evaluate(&args, &fx.root)
    };
    let clean = gate(&fx);
    assert_eq!(clean.code, 0, "{}", clean.stdout);

    // Control: without the exclusion in the index the gate sees the clash the door refuses.
    git(
        &fx.root,
        &["rm", "-q", "--cached", ".codescout/key-space.toml"],
    );
    let clash = codescout::cli::key_gate::evaluate(
        &codescout::cli::key_gate::KeyGateArgs {
            project: Some(fx.root.clone()),
            staged: false,
            json: false,
        },
        &fx.root,
    );
    assert_eq!(clash.code, 1, "{}", clash.stdout);
}

/// With no exclusion the door refuses a singleton whose template file holds its key, and the
/// refusal says what to add. Nothing is made.
#[test]
fn a_singleton_template_without_the_key_space_exclusion_is_refused_with_the_remedy() {
    let fx = repo_fixture();
    opt_in(&fx);
    singleton_notes_template(&fx);
    let out = boxed(&fx, &["new", "notes", "--title", "N"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    let mut lines = shown.lines();
    let first = lines.next().unwrap();
    assert!(
        first.starts_with("NOT DONE — ")
            && first.contains(".codescout/box/templates/notes/readme.md"),
        "{shown}"
    );
    assert_eq!(
        lines.next(),
        Some("list .codescout/box/templates under exclude in .codescout/key-space.toml: a template file is not a document, and commit that file together with the new box"),
        "{shown}"
    );
    assert_eq!(lines.next(), None, "{shown}");
    assert!(!fx.root.join("docs/boxes").exists());
}

/// The repository template `notes`: a ledger, and one per repository.
fn singleton_notes_template(fx: &Fixture) {
    let dir = fx.root.join(".codescout/box/templates");
    std::fs::create_dir_all(dir.join("notes")).unwrap();
    std::fs::write(
        dir.join("notes/readme.md"),
        "---\nlifetime: ledger\nsingleton: true\nsummary: repo notes\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n",
    )
    .unwrap();
}
/// The words of the printed `git add` line, without the leading `commit it:`.
fn printed_add(shown: &str) -> Vec<String> {
    shown
        .lines()
        .find_map(|l| l.strip_prefix("commit it:  "))
        .unwrap_or_else(|| panic!("no commit line in {shown}"))
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// Run the printed `git add` line (its words after `git`) in `dir`.
fn run_printed_add(words: &[String], dir: &std::path::Path) -> std::process::Output {
    assert_eq!(words[0], "git", "{words:?}");
    Command::new("git")
        .args(&words[1..])
        .current_dir(dir)
        .output()
        .unwrap()
}

/// From a subfolder the printed lines carry `git -C <root>`, and the printed `git add` works there:
/// the old root-relative line fails in the same folder (control).
// mutation: print the paths without `git -C <root>` (drop the `from_root` test in `make`).
#[test]
fn the_printed_commit_line_runs_from_a_subdirectory() {
    let fx = repo_fixture();
    opt_in(&fx);
    let sub = fx.root.join("src/deep");
    std::fs::create_dir_all(&sub).unwrap();
    let out = boxed_at(
        &fx,
        &sub,
        None,
        &["new", "worklog", "from-sub/from-sub", "--title", "T"],
    );
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    let root = fx.root.canonicalize().unwrap();
    let words = printed_add(&shown);
    let rel = "docs/boxes/from-sub/from-sub/readme.md";
    let box_rel = "docs/boxes/from-sub/readme.md";
    assert_eq!(
        words,
        ["git", "-C", root.to_str().unwrap(), "add", box_rel, rel],
        "{shown}"
    );
    let commit = shown.lines().find(|l| l.contains(" commit -m ")).unwrap();
    assert!(
        commit.trim_start().starts_with(&format!(
            "git -C {} commit -m \"docs(trackers): the box from-sub, made from the template worklog\" -- {box_rel} {rel}",
            root.display()
        )),
        "{shown}"
    );
    let added = run_printed_add(&words, &sub);
    assert!(added.status.success(), "{}", text(&added.stderr));
    assert_eq!(
        git(&fx.root, &["status", "--porcelain", "--", box_rel, rel]),
        // git sorts by path: `from-sub/from-sub/` before `from-sub/readme.md`.
        format!("A  {rel}\nA  {box_rel}")
    );

    // Control: the root-relative line, run in the same subfolder, does not find the file.
    let old = Command::new("git")
        .args(["add", rel])
        .current_dir(&sub)
        .output()
        .unwrap();
    assert!(
        !old.status.success(),
        "the old line worked from the subfolder"
    );
}

/// Run the printed command line `line` with `sh` in `dir`, with the git configuration of the
/// repository alone.
#[cfg(unix)]
fn run_printed(fx: &Fixture, dir: &std::path::Path, line: &str) -> Output {
    let mut cmd = Command::new("sh");
    cmd.args(["-c", line])
        .current_dir(dir)
        .env("HOME", fx.state.path())
        .env("XDG_CONFIG_HOME", fx.state.path())
        .env("GIT_CONFIG_NOSYSTEM", "1");
    for var in ["GIT_DIR", "GIT_INDEX_FILE", "GIT_WORK_TREE", "GIT_PREFIX"] {
        cmd.env_remove(var);
    }
    cmd.output().unwrap()
}

/// The command in `shown` after `lead`, which ends its line.
#[cfg(unix)]
fn command_after<'a>(shown: &'a str, lead: &str) -> &'a str {
    shown
        .lines()
        .find_map(|l| l.split_once(lead))
        .unwrap_or_else(|| panic!("no {lead:?} in {shown}"))
        .1
}

/// The command `line`, printed by a call from `sub`, commits there; the same command without
/// `-C <root>` fails there (control).
#[cfg(unix)]
fn assert_commits_from(fx: &Fixture, sub: &std::path::Path, line: &str) {
    let at = format!("git -C {} ", fx.root.canonicalize().unwrap().display());
    assert_eq!(line.matches(&at).count(), 2, "{line}");
    let bare = run_printed(fx, sub, &line.replace(&at, "git "));
    assert!(!bare.status.success(), "the bare line worked: {line}");
    let ran = run_printed(fx, sub, line);
    assert_eq!(
        ran.status.code(),
        Some(0),
        "{line}\n{}{}",
        text(&ran.stdout),
        text(&ran.stderr)
    );
}

// The first `add` prints two commands: the refusal of the commit step on stderr and the lines of the
// skeleton on stdout. Both work in the folder of the call, in either order, and leave nothing behind.
// mutation: drop `commit_line_here` from `uncommitted_readme_refusal`.
#[cfg(unix)]
#[test]
fn the_commit_lines_of_a_first_add_run_from_a_subdirectory_in_either_order() {
    const LEAD: &str = "commit them first, with their entries: ";
    for skeleton_first in [false, true] {
        let fx = fresh_repository(true);
        git(&fx.root, &["config", "user.name", "t"]);
        git(&fx.root, &["config", "user.email", "t@example.com"]);
        let sub = fx.root.join("src/deep");
        std::fs::create_dir_all(&sub).unwrap();
        let out = boxed_at(&fx, &sub, None, &FIRST_ADD);
        let (shown, said) = (text(&out.stdout), text(&out.stderr));
        assert_eq!(out.status.code(), Some(0), "{shown}{said}");
        let refusal = command_after(&said, LEAD);
        let skeleton: Vec<&str> = skeleton_lines(&shown)
            .into_iter()
            .filter_map(|l| l.strip_prefix("skeleton: "))
            .filter(|l| l.starts_with("git "))
            .collect();
        assert_eq!(skeleton.len(), 2, "{shown}");
        let run_skeleton = || {
            for line in &skeleton {
                let ran = run_printed(&fx, &sub, line);
                assert!(ran.status.success(), "{line}\n{}", text(&ran.stderr));
            }
        };
        if skeleton_first {
            run_skeleton();
        }
        assert_commits_from(&fx, &sub, refusal);
        if !skeleton_first {
            run_skeleton();
        }
        let left = ["status", "--porcelain", "--", "docs", ".gitignore"];
        assert_eq!(git(&fx.root, &left), "");
        git(&fx.root, &["cat-file", "-e", "HEAD:.codescout/harness.md"]);
    }

    // At the root the line stays short.
    let fx = fresh_repository(true);
    let out = boxed(&fx, &FIRST_ADD);
    let said = text(&out.stderr);
    let line = command_after(&said, LEAD);
    assert!(line.starts_with("git add -- docs/boxes/"), "{said}");
    assert!(line.contains(" && git commit -m "), "{said}");
}

// mutation: pass another folder than the root to `commit_line_here` in `uncommitted_readme_refusal`.
#[cfg(unix)]
#[test]
fn an_add_into_a_box_with_an_uncommitted_readme_prints_a_line_that_runs_from_a_subdirectory() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[]);
    let dir = fx.root.join("docs/boxes/l/l");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("readme.md"),
        "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, done: terminal}\ninitial_status: open\ncommit: new-entries\n---\n",
    )
    .unwrap();
    let sub = fx.root.join("src/deep");
    std::fs::create_dir_all(&sub).unwrap();
    let body = body_file(&fx, "It broke.\n");
    let out = boxed_at(
        &fx,
        &sub,
        None,
        &["l/l", "add", "--title", "One", "--text", "body", &body],
    );
    let said = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{}{said}", text(&out.stdout));
    let line = command_after(&said, "commit it first, with its entries: ");
    assert_commits_from(&fx, &sub, line);
    assert_eq!(git(&fx.root, &["status", "--porcelain", "docs"]), "");
}

// mutation: drop `commit_line_here` from `say_not_recorded`.
#[cfg(unix)]
#[test]
fn the_commit_line_of_an_entry_that_was_not_recorded_runs_from_a_subdirectory() {
    let fx = flush_fixture();
    opt_in(&fx);
    // A file where the folder of the records should be: the record cannot be written.
    let state = fx.root.join(".codescout/box/state");
    std::fs::create_dir_all(state.parent().unwrap()).unwrap();
    std::fs::write(&state, "not a folder\n").unwrap();
    let sub = fx.root.join("src/deep");
    std::fs::create_dir_all(&sub).unwrap();
    let body = body_file(&fx, "It broke.\n");
    let words = ["bugs", "add", "--title", "One", "--text", "body", &body];
    let out = boxed_at(&fx, &sub, Some("s1"), &words);
    let said = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{}{said}", text(&out.stdout));
    assert!(said.contains("not recorded: "), "{said}");
    assert_commits_from(&fx, &sub, command_after(&said, "commit by hand: "));

    // At the root the line stays short.
    let words = ["bugs", "add", "--title", "Two", "--text", "body", &body];
    let said = text(&boxed_in(&fx, Some("s1"), &words).stderr);
    assert!(said.contains("commit by hand: git add -- docs/"), "{said}");
}

/// With `--project` at another repository, from a folder outside it, the printed line names it.
#[test]
fn the_printed_commit_line_names_the_repository_given_by_project() {
    let fx = repo_fixture();
    opt_in(&fx);
    let outside = fx.state.path();
    let root = fx.root.canonicalize().unwrap();
    let out = boxed_at(
        &fx,
        outside,
        None,
        &[
            "new",
            "--project",
            root.to_str().unwrap(),
            "worklog",
            "y/y",
            "--title",
            "T",
        ],
    );
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    let words = printed_add(&shown);
    let rel = "docs/boxes/y/y/readme.md";
    let box_rel = "docs/boxes/y/readme.md";
    assert_eq!(
        words,
        ["git", "-C", root.to_str().unwrap(), "add", box_rel, rel],
        "{shown}"
    );
    let added = run_printed_add(&words, outside);
    assert!(added.status.success(), "{}", text(&added.stderr));
    assert_eq!(
        git(&fx.root, &["status", "--porcelain", "--", box_rel, rel]),
        format!("A  {box_rel}\nA  {rel}")
    );
    // `--json` names the root too, and only then.
    let json = boxed_at(
        &fx,
        outside,
        None,
        &[
            "new",
            "--project",
            root.to_str().unwrap(),
            "worklog",
            "z",
            "--title",
            "T",
            "--json",
        ],
    );
    let v: serde_json::Value = serde_json::from_str(text(&json.stdout).trim()).unwrap();
    assert_eq!(v["root"], root.to_str().unwrap(), "{v}");
}

/// `--project` after the template name, naming a directory that exists, is the project of the call:
/// it is read as if it had come before the name.
#[test]
fn project_after_the_template_name_is_read_as_before_it_and_makes_the_box() {
    let fx = repo_fixture();
    opt_in(&fx);
    let out = boxed(
        &fx,
        &[
            "new",
            "worklog",
            "x/x",
            "--title",
            "T",
            "--project",
            fx.root.to_str().unwrap(),
        ],
    );
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(
        shown.starts_with("created docs/boxes/x/x/readme.md from template worklog"),
        "{shown}"
    );
    assert!(fx.root.join("docs/boxes/x/x/readme.md").exists());
}

/// The same in the `--project=<dir>` spelling and from a directory that is no repository.
#[test]
fn project_after_the_template_name_is_read_as_before_it_in_each_spelling_and_from_outside() {
    let fx = repo_fixture();
    opt_in(&fx);
    let outside = tempfile::tempdir().unwrap();
    let root = fx.root.to_str().unwrap();
    let equals = format!("--project={root}");
    // The flag names a directory that exists, so it is the project in both spellings and from a
    // directory that is no repository: the refusal is then the template lookup's, not the flag's.
    for (dir, args) in [
        (
            &fx.root,
            vec!["new", "nope", "k", "--title", "T", "--project", root],
        ),
        (
            &fx.root,
            vec!["new", "nope", "k", "--title", "T", equals.as_str()],
        ),
        (
            &outside.path().to_path_buf(),
            vec!["new", "nope", "k", "--title", "T", "--project", root],
        ),
    ] {
        let out = boxed_at(&fx, dir, None, &args);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {shown}");
        assert!(
            shown.starts_with("NOT DONE — no template named \"nope\""),
            "{args:?}: {shown}"
        );
    }
    assert!(!fx.root.join("docs/boxes").exists());
    // The same flag from outside the repository makes the box in the repository it names.
    let out = boxed_at(
        &fx,
        outside.path(),
        None,
        &["new", "worklog", "k/k", "--title", "T", equals.as_str()],
    );
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(fx.root.join("docs/boxes/k/k/readme.md").exists());
}

/// A broken `worklog/` replaces the built-in: the list names it as broken only, and the make
/// of the name refuses with the folder and what to do; another valid template beside it still makes.
#[test]
fn a_broken_worklog_folder_is_listed_as_broken_only_and_another_template_still_makes() {
    let fx = repo_fixture();
    opt_in(&fx);
    let dir = fx.root.join(".codescout/box/templates");
    std::fs::create_dir_all(dir.join("worklog")).unwrap();
    std::fs::create_dir_all(dir.join("ledgerish")).unwrap();
    std::fs::write(
        dir.join("worklog/readme.md"),
        "---\nsummary: no lifetime\n---\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("ledgerish/readme.md"),
        "---\nlifetime: ledger\nsummary: a ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n",
    )
    .unwrap();
    let list = boxed(&fx, &["new"]);
    let shown = text(&list.stdout);
    assert_eq!(list.status.code(), Some(0), "{shown}");
    assert!(
        !shown
            .lines()
            .any(|l| l.trim_start().starts_with("worklog ")),
        "worklog is offered beside its broken file: {shown}"
    );
    assert!(shown.contains("broken: worklog/: "), "{shown}");
    assert!(shown.contains("  ledgerish"), "{shown}");

    let refused = boxed(&fx, &["new", "worklog", "x", "--title", "T"]);
    let shown = text(&refused.stdout);
    assert_eq!(refused.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with("NOT DONE — the template worklog is broken (worklog/): "),
        "{shown}"
    );
    assert!(
        shown.contains("; fix or delete it in the templates folder of the repository"),
        "{shown}"
    );
    assert_eq!(shown.lines().count(), 1, "{shown}");
    assert!(!fx.root.join("docs/boxes").exists());

    let made = boxed(&fx, &["new", "ledgerish", "my-ledger", "--title", "L"]);
    assert_eq!(made.status.code(), Some(0), "{}", text(&made.stdout));
    assert!(fx
        .root
        .join("docs/boxes/my-ledger/my-ledger/readme.md")
        .is_file());
}

/// A stray `worklog.md` file in the templates folder is broken with the move remedy, and it
/// claims its name: the list and the make agree, and the make names the file.
#[test]
fn a_stray_template_file_is_listed_as_broken_with_the_move_remedy_and_claims_its_name() {
    let fx = repo_fixture();
    let dir = fx.root.join(".codescout/box/templates");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("worklog.md"), "---\nsummary: no lifetime\n---\n").unwrap();
    let list = boxed(&fx, &["new"]);
    let shown = text(&list.stdout);
    assert_eq!(list.status.code(), Some(0), "{shown}");
    assert!(
        !shown
            .lines()
            .any(|l| l.trim_start().starts_with("worklog ")),
        "worklog is offered beside its stray file: {shown}"
    );
    assert!(
        shown.contains(&format!("broken: worklog.md: {STRAY_REMEDY}\n")),
        "{shown}"
    );
    let refused = boxed(&fx, &["new", "worklog", "x", "--title", "T"]);
    let shown = text(&refused.stdout);
    assert_eq!(refused.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with(&format!(
            "NOT DONE — the template worklog is broken (worklog.md): {STRAY_REMEDY}"
        )),
        "{shown}"
    );
    assert!(
        shown.ends_with(&format!("{STRAY_REMEDY}\n")) && !shown.contains("fix or delete"),
        "one remedy, not two: {shown}"
    );
    // The remedy names a file of the templates folder; the key-space hint is no part of it.
    assert_eq!(shown.lines().count(), 1, "{shown}");
    assert!(!fx.root.join("docs/boxes").exists());
}

/// The remedy of a stray `worklog.md` with no folder of its name.
const STRAY_REMEDY: &str = "a template is a folder; run mkdir -p .codescout/box/templates/worklog && git mv .codescout/box/templates/worklog.md .codescout/box/templates/worklog/readme.md";

/// A stray `notes.md` beside a good folder `notes/` leaves the folder the template: the box is
/// made from it, and the file is listed as broken with the remedy to delete it.
#[test]
fn a_stray_file_beside_a_good_template_folder_does_not_disable_the_folder() {
    let fx = repo_fixture();
    opt_in(&fx);
    let dir = fx.root.join(".codescout/box/templates");
    std::fs::create_dir_all(dir.join("notes")).unwrap();
    std::fs::write(dir.join("notes/readme.md"), BUNDLE_README).unwrap();
    std::fs::write(dir.join("notes.md"), "stray\n").unwrap();
    let list = boxed(&fx, &["new"]);
    let shown = text(&list.stdout);
    assert_eq!(list.status.code(), Some(0), "{shown}");
    assert!(
        shown.lines().any(|l| l.trim_start().starts_with("notes ")),
        "the folder is still offered: {shown}"
    );
    assert!(
        shown.contains(
            "broken: notes.md: a template is a folder; delete this file, notes/ is the template\n"
        ),
        "{shown}"
    );
    let made = boxed(&fx, &["new", "notes", "k/k", "--title", "K"]);
    let shown = text(&made.stdout);
    assert_eq!(made.status.code(), Some(0), "{shown}");
    assert!(
        shown.starts_with("created docs/boxes/k/k/readme.md from template notes"),
        "{shown}"
    );
    assert!(fx.root.join("docs/boxes/k/k/readme.md").is_file());
}

// ---- `codescout box new <path>`: a template folder given by path ------------------------------

/// The verb of the fixture bundle: it imports the helper module, which its test replaces.
const BUNDLE_NOTE_PY: &str =
    "\"\"\"File one note.\"\"\"\nimport codescout\n\n\ndef main():\n    return codescout\n";

/// The test of the fixture bundle, written as a test that travels in a bundle must be: it finds its
/// verb at `parent.parent / "note.py"` (`scripts/`) and its box key at the name of the collection folder (the
/// folder above `scripts/` in the box the make wrote, the bundle folder in the bundle), loads the
/// verb by path, starts no binary, and puts a fake `codescout` module in `sys.modules`. It asserts
/// that the key of the box is `recon`, the key the test that runs it makes the box with: a copy
/// that lands one folder off has another key, and the assertion fails.
const BUNDLE_NOTE_TEST_PY: &str = r#""""Tests for the `note` verb of a bundle, in the bundle and in the box it makes."""
import importlib.util
import sys
import types
from pathlib import Path

BOX_DIR = Path(__file__).resolve().parent.parent
VERB_PATH = BOX_DIR / "note.py"
KEY = (BOX_DIR.parent if BOX_DIR.name == "scripts" else BOX_DIR).name


class FakeCodescout(types.ModuleType):
    """A stand-in for the helper module: no test starts a binary."""

    def __init__(self):
        super().__init__("codescout")
        self.creates = []


def load_verb(monkeypatch):
    fake = FakeCodescout()
    monkeypatch.setitem(sys.modules, "codescout", fake)
    spec = importlib.util.spec_from_file_location(f"{KEY}_note", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module, fake


def test_the_verb_loads_by_path_and_the_box_has_its_key(monkeypatch):
    module, fake = load_verb(monkeypatch)
    assert module.main() is fake
    assert KEY == "recon"
"#;

/// The readme of the fixture bundle: the one of the built-in `worklog` (a stream, version 1).
const BUNDLE_README: &str = include_str!("../src/cli/boxes/templates/worklog/readme.md");

/// The readme of the `adr` template of this repository.
const ADR_README: &str = include_str!("../.codescout/box/templates/adr/readme.md");

/// The readme of a minimal ledger template of a repository that names no default box (no `box:` key).
const NO_BOX_README: &str = "---\nlifetime: ledger\nsingleton: false\nsummary: notes of one kind\nversion: 1\nentry_kinds:\n- note\nstatuses:\n  open: open\n  done: terminal\ninitial_status: open\ncommit: new-entries\nkey_style: dated\nhot_cap: 12\n---\n\n# {title}\n\nNotes of one kind.\n";

/// A bundle folder `name` in `parent`: the readme, and below `scripts/` the verb `note` and its test.
fn bundle_in(parent: &std::path::Path, name: &str) -> std::path::PathBuf {
    let dir = parent.join(name);
    std::fs::create_dir_all(dir.join("scripts/tests")).unwrap();
    std::fs::write(dir.join("readme.md"), BUNDLE_README).unwrap();
    std::fs::write(dir.join("scripts/note.py"), BUNDLE_NOTE_PY).unwrap();
    std::fs::write(dir.join("scripts/tests/test_note.py"), BUNDLE_NOTE_TEST_PY).unwrap();
    dir
}

/// A fresh temp dir with the fixture bundle `recon` in `bundles/`.
fn recon_bundle() -> (tempfile::TempDir, std::path::PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = bundle_in(&tmp.path().join("bundles"), "recon");
    (tmp, dir)
}

/// `box new <bundle> recon --title Recon`, run in the fixture project.
fn new_recon(fx: &Fixture, bundle: &std::path::Path) -> Output {
    boxed(
        fx,
        &[
            "new",
            bundle.to_str().unwrap(),
            "recon/recon",
            "--title",
            "Recon",
        ],
    )
}

/// The paths that follow `git add` on the one line of `shown` that holds it.
fn git_add_paths(shown: &str) -> Vec<String> {
    let lines: Vec<&str> = shown.lines().filter(|l| l.contains("git add ")).collect();
    assert_eq!(lines.len(), 1, "one git add line: {shown}");
    let (_, paths) = lines[0].split_once("git add ").unwrap();
    paths.split_whitespace().map(str::to_string).collect()
}

/// What `git status --porcelain` says of `fx`, to tell that a refused make changed nothing.
fn porcelain(fx: &Fixture) -> String {
    git(&fx.root, &["status", "--porcelain", "-uall"])
}

/// Every file under `dir`, sorted; none when `dir` is not there.
fn files_under(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.file_type().unwrap().is_dir() {
                stack.push(entry.path());
            } else {
                found.push(entry.path());
            }
        }
    }
    found.sort();
    found
}

/// Every folder named `scripts` below `docs/boxes/`, sorted: none when a make copied no verb.
fn scripts_folders(fx: &Fixture) -> Vec<std::path::PathBuf> {
    entries_under(&fx.root.join("docs/boxes"))
        .into_iter()
        .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n == "scripts"))
        .collect()
}

const RECON_README: &str = "docs/boxes/recon/recon/readme.md";
const RECON_NOTE: &str = "docs/boxes/recon/recon/scripts/note.py";
const RECON_TEST: &str = "docs/boxes/recon/recon/scripts/tests/test_note.py";

#[test]
fn box_new_from_a_path_copies_the_verbs_and_tests_and_records_the_version() {
    let fx = repo_fixture();
    opt_in(&fx);
    with_skeleton(&fx);
    let (_tmp, bundle) = recon_bundle();
    let out = new_recon(&fx, &bundle);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}\n{}", text(&out.stderr));
    assert!(
        shown.starts_with(&format!("created {RECON_README} from template recon\n")),
        "{shown}"
    );
    assert!(
        shown.lines().any(|l| l.starts_with("copied:")
            && l.contains("note")
            && l.contains("docs/boxes/recon/recon/scripts/")),
        "the answer names the verb: {shown}"
    );
    assert_eq!(
        git_add_paths(&shown),
        [
            "docs/boxes/recon/readme.md",
            RECON_README,
            RECON_NOTE,
            RECON_TEST
        ],
        "{shown}"
    );
    assert_eq!(
        std::fs::read(fx.root.join(RECON_NOTE)).unwrap(),
        BUNDLE_NOTE_PY.as_bytes()
    );
    assert_eq!(
        std::fs::read(fx.root.join(RECON_TEST)).unwrap(),
        BUNDLE_NOTE_TEST_PY.as_bytes()
    );
    let readme = std::fs::read_to_string(fx.root.join(RECON_README)).unwrap();
    assert!(
        readme.contains("template: recon\n") && readme.contains("template_version: 1\n"),
        "{readme}"
    );
    assert!(
        !shown.lines().any(|l| l.starts_with("note: ")),
        "a bundle with a version and no stray file has no note: {shown}"
    );
    let open = boxed(&fx, &["recon"]);
    assert_eq!(open.status.code(), Some(0), "{}", text(&open.stdout));
}

/// A bundle's `scripts/` lands as the collection's `scripts/`, and the verb in it runs: its
/// docstring is what `--help` prints.
#[test]
fn box_new_from_a_template_with_a_verb_makes_the_collection_with_its_scripts() {
    let fx = repo_fixture();
    opt_in(&fx);
    let (_tmp, bundle) = recon_bundle();
    let out = new_recon(&fx, &bundle);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}\n{}", text(&out.stderr));
    for rel in [RECON_README, RECON_NOTE, RECON_TEST] {
        assert!(fx.root.join(rel).is_file(), "{rel}: {shown}");
    }
    let help = boxed(&fx, &["recon/recon", "note", "--help"]);
    let helped = text(&help.stdout);
    assert_eq!(
        help.status.code(),
        Some(0),
        "{helped}\n{}",
        text(&help.stderr)
    );
    assert!(helped.contains("File one note."), "{helped}");
}

/// The root ledger's verbs are the root scripts: a make of `runtime/runtime` from a bundle with a
/// verb copies it to `docs/boxes/scripts/`, where it runs, and the answer names that folder.
#[test]
fn box_new_from_a_bundle_with_a_verb_as_the_root_ledger_copies_to_the_root_scripts() {
    let fx = repo_fixture();
    opt_in(&fx);
    let (_tmp, bundle) = recon_bundle();
    let out = boxed(
        &fx,
        &[
            "new",
            bundle.to_str().unwrap(),
            "runtime/runtime",
            "--title",
            "Runtime",
        ],
    );
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}\n{}", text(&out.stderr));
    assert!(
        fx.root.join("docs/boxes/scripts/note.py").is_file(),
        "{shown}"
    );
    assert!(
        fx.root
            .join("docs/boxes/scripts/tests/test_note.py")
            .is_file(),
        "{shown}"
    );
    assert!(
        !fx.root.join("docs/boxes/runtime/runtime/scripts").exists(),
        "no folder of scripts that never run: {shown}"
    );
    assert!(shown.contains("docs/boxes/scripts/"), "{shown}");
    let help = boxed(&fx, &["note", "--help"]);
    let helped = text(&help.stdout);
    assert_eq!(
        help.status.code(),
        Some(0),
        "{helped}\n{}",
        text(&help.stderr)
    );
    assert!(helped.contains("File one note."), "{helped}");
    let check = boxed(&fx, &["check"]);
    let checked = text(&check.stdout);
    assert!(!checked.contains("never run"), "{checked}");
}

/// A bundle verb named like a root verb that is there is refused before anything is written.
#[test]
fn a_bundle_verb_named_like_a_root_verb_is_refused_before_any_write() {
    let fx = repo_fixture();
    opt_in(&fx);
    std::fs::create_dir_all(fx.root.join("docs/boxes/scripts")).unwrap();
    std::fs::write(fx.root.join("docs/boxes/scripts/note.py"), "mine\n").unwrap();
    let (_tmp, bundle) = recon_bundle();
    let before = porcelain(&fx);
    let out = boxed(
        &fx,
        &[
            "new",
            bundle.to_str().unwrap(),
            "runtime/runtime",
            "--title",
            "Runtime",
        ],
    );
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.contains("docs/boxes/scripts/note.py already exists; give another name"),
        "{shown}"
    );
    assert_eq!(porcelain(&fx), before, "nothing was written: {shown}");
    assert_eq!(
        std::fs::read_to_string(fx.root.join("docs/boxes/scripts/note.py")).unwrap(),
        "mine\n"
    );
    assert!(!fx.root.join("docs/boxes/runtime").exists(), "{shown}");
    assert!(
        !fx.root.join("docs/boxes/scripts/tests").exists(),
        "{shown}"
    );
}

/// Everything a make from a bundle with verbs writes sits under `docs/boxes/` (its readme, and its
/// verbs and tests in the collection's `scripts/` folder) or `.codescout/box/`: nothing is written
/// to `.codescout/scripts`, `.codescout/state` or `.codescout/templates`, the old folders.
#[test]
fn box_folders_hold_everything_a_make_writes_under_the_box_dir() {
    let fx = repo_fixture();
    opt_in(&fx);
    with_skeleton(&fx);
    let (_tmp, bundle) = recon_bundle();
    let out = new_recon(&fx, &bundle);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\n{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    let status = porcelain(&fx);
    let written: Vec<&str> = status
        .lines()
        .filter_map(|l| l.get(3..))
        .map(str::trim)
        .collect();
    assert!(
        written
            .iter()
            .any(|p| p.starts_with("docs/boxes/recon/recon/scripts/")),
        "the verbs are in the scripts folder of the collection: {status}"
    );
    // The fixture's own configuration, its `.gitignore` and the write lock are not the box system's.
    let not_the_boxes = |p: &str| {
        p == ".codescout/project.toml"
            || p == ".gitignore"
            || p.starts_with(".codescout/write.lock")
    };
    for p in &written {
        assert!(
            p.starts_with(".codescout/box/") || p.starts_with("docs/boxes/") || not_the_boxes(p),
            "{p} is written outside `.codescout/box/` and `docs/boxes/`: {status}"
        );
    }
    for folder in ["scripts", "state", "templates"] {
        let old = format!(".codescout/{folder}");
        assert!(!fx.root.join(&old).exists(), "{old} must not be written");
    }
}

/// The bytes of the fixture test follow the convention, so they pass where the make put them.
#[test]
fn the_test_that_travels_in_a_bundle_passes_where_the_make_put_it() {
    let fx = repo_fixture();
    opt_in(&fx);
    let (_tmp, bundle) = recon_bundle();
    let out = new_recon(&fx, &bundle);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    // The fixture test asserts that the key of the box is `recon`: a copy one folder off fails it.
    let shown = match run_pytest(&fx.root.join(RECON_TEST)) {
        Ok(shown) => shown,
        Err(why) => {
            eprintln!(
                "SKIPPED the_test_that_travels_in_a_bundle_passes_where_the_make_put_it: {why}"
            );
            return;
        }
    };
    assert!(
        shown.lines().any(|l| l.starts_with("1 passed")),
        "exactly one test was collected and passed: {shown}"
    );
    assert!(
        !shown.contains("failed") && !shown.contains("error"),
        "pytest reports no failure: {shown}"
    );
}

/// Run pytest on `test` and return its output when it ran and exited 0. `Err` is the reason the
/// check cannot be made on this machine (no python3, no pytest); a run that fails panics with its
/// output.
fn run_pytest(test: &std::path::Path) -> Result<String, String> {
    let ran = Command::new("python3")
        .args(["-m", "pytest", "-q", "-p", "no:cacheprovider"])
        .arg(test)
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output()
        .map_err(|e| format!("python3 cannot run: {e}"))?;
    let shown = format!("{}{}", text(&ran.stdout), text(&ran.stderr));
    if shown.contains("No module named pytest") {
        return Err("pytest is not installed for python3".to_string());
    }
    assert!(ran.status.success(), "{shown}");
    Ok(shown)
}

/// A key that is no key is refused as such before any path is built from it: not as "the box
/// ../ledgers exists", which reads the folder the path names.
#[test]
fn a_key_that_is_a_path_is_refused_as_no_key_before_a_folder_is_read() {
    let fx = repo_fixture();
    let (_tmp, bundle) = recon_bundle();
    // A folder that the key `../ledgers` reaches from `docs/boxes/<key>/<key>` (that is
    // `docs/ledgers`), and that holds a file: were the key read as a path, the answer would be that
    // the box exists.
    let ledgers = fx.root.join("docs/ledgers");
    std::fs::create_dir_all(&ledgers).unwrap();
    std::fs::create_dir_all(fx.root.join("docs/boxes")).unwrap();
    std::fs::write(ledgers.join("kept.md"), "kept\n").unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "ledgers"]);
    let out = boxed(
        &fx,
        &[
            "new",
            bundle.to_str().unwrap(),
            "../ledgers",
            "--title",
            "T",
        ],
    );
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with(
            "NOT DONE — \"../ledgers\" is not a key or an address <box>/<collection>; "
        ),
        "{shown}"
    );
    assert!(!shown.contains("exists"), "{shown}");
    assert_eq!(porcelain(&fx), "", "the refused make wrote nothing");
    assert!(scripts_folders(&fx).is_empty());
}

/// The names of the verbs in the answer are shown as the list shows them: a control character of a
/// file name is written as its escape, in the `copied:` line and in the commit line.
#[test]
fn a_verb_name_with_a_control_character_is_never_printed_raw() {
    let fx = repo_fixture();
    opt_in(&fx);
    let (_tmp, bundle) = recon_bundle();
    std::fs::write(bundle.join("scripts/e\u{1b}sc.py"), "x = 1\n").unwrap();
    std::fs::write(
        bundle.join("scripts/tests/test_e\u{1b}sc.py"),
        "def test_x(): pass\n",
    )
    .unwrap();
    let out = new_recon(&fx, &bundle);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}\n{}", text(&out.stderr));
    assert!(
        !shown.chars().any(|c| c.is_control() && c != '\n'),
        "no raw control character: {shown:?}"
    );
    assert!(
        shown
            .lines()
            .any(|l| l.starts_with("copied:") && l.contains("e\\u{1b}sc")),
        "the verb is named by its escape: {shown:?}"
    );
    assert!(fx
        .root
        .join("docs/boxes/recon/recon/scripts/e\u{1b}sc.py")
        .is_file());
}

/// `codescout box new --project <fixture> <args…>` run in `dir`, a folder a path argument is read
/// from (it need not be inside the fixture project).
fn new_in_dir(fx: &Fixture, dir: &std::path::Path, args: &[&str]) -> Output {
    let mut all = vec!["new", "--project", fx.root.to_str().unwrap()];
    all.extend_from_slice(args);
    boxed_at(fx, dir, None, &all)
}

/// A bare name that no template has, beside a folder of that name with `readme.md` in the working
/// directory of the call, is read as the folder `./<name>`: the same box as `box new ./<name>`,
/// and one line that says what was understood.
#[test]
fn a_bare_name_that_no_template_has_is_read_as_the_folder_and_says_so() {
    let (_tmp, bundle) = recon_bundle();
    let bundles = bundle.parent().unwrap().to_path_buf();
    let note = "note: read ./recon as the template folder";
    // The bare name and `./recon` make the same box, with the same answer but for the note.
    let by_path = repo_fixture();
    opt_in(&by_path);
    with_skeleton(&by_path);
    let by_path_out = new_in_dir(
        &by_path,
        &bundles,
        &["./recon", "recon/recon", "--title", "Recon"],
    );
    let by_path_shown = text(&by_path_out.stdout);
    assert_eq!(by_path_out.status.code(), Some(0), "{by_path_shown}");
    assert!(!by_path_shown.contains("note:"), "{by_path_shown}");
    let fx = repo_fixture();
    opt_in(&fx);
    with_skeleton(&fx);
    let out = new_in_dir(&fx, &bundles, &["recon", "recon/recon", "--title", "Recon"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}\n{}", text(&out.stderr));
    // The answers differ only in the path of each fixture repository.
    let at_root = |shown: &str, fx: &Fixture| shown.replace(fx.root.to_str().unwrap(), "<root>");
    assert_eq!(
        at_root(&shown, &fx),
        format!("{}{note}\n", at_root(&by_path_shown, &by_path))
    );
    for rel in [RECON_README, RECON_NOTE, RECON_TEST] {
        assert_eq!(
            std::fs::read(fx.root.join(rel)).unwrap(),
            std::fs::read(by_path.root.join(rel)).unwrap(),
            "{rel}"
        );
    }
    // The JSON answer carries the same text in its notes.
    let fx = repo_fixture();
    opt_in(&fx);
    let out = new_in_dir(
        &fx,
        &bundles,
        &["recon", "recon/recon", "--title", "Recon", "--json"],
    );
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    let v: serde_json::Value = serde_json::from_str(&shown).expect("one JSON object");
    assert_eq!(v["done"], true, "{v}");
    assert_eq!(
        v["notes"],
        serde_json::json!(["read ./recon as the template folder"]),
        "{v}"
    );
}

/// A bare name that a template has is the template: it says nothing, and the folder of that name
/// in the working directory is not read.
#[test]
fn a_bare_name_that_a_template_has_is_the_template_and_says_nothing() {
    let fx = repo_fixture();
    opt_in(&fx);
    let tmp = tempfile::tempdir().unwrap();
    bundle_in(tmp.path(), "worklog");
    let out = new_in_dir(&fx, tmp.path(), &["worklog", "k/k", "--title", "K"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(
        shown.starts_with("created docs/boxes/k/k/readme.md from template worklog\n"),
        "{shown}"
    );
    assert!(!shown.contains("note:"), "{shown}");
    assert!(
        scripts_folders(&fx).is_empty(),
        "the built-in has no verb: the folder was not read"
    );
}

/// A bare name with a broken entry of that name is refused as broken: the folder of that name in
/// the working directory is not read.
#[test]
fn a_bare_name_with_a_broken_entry_of_that_name_is_refused() {
    let fx = repo_fixture();
    let broken = fx.root.join(".codescout/box/templates/recon");
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(broken.join("readme.md"), "---\nsummary: no lifetime\n---\n").unwrap();
    let (_tmp, bundle) = recon_bundle();
    let bundles = bundle.parent().unwrap().to_path_buf();
    let out = new_in_dir(&fx, &bundles, &["recon", "recon", "--title", "Recon"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with("NOT DONE — the template recon is broken (recon/): "),
        "{shown}"
    );
    assert!(!shown.contains("note:"), "{shown}");
    assert_eq!(shown.lines().count(), 1, "{shown}");
    assert!(!fx.root.join("docs/boxes/recon").exists());
    assert!(scripts_folders(&fx).is_empty());
}

/// A bare name whose folder is itself a broken bundle gets the reason of the bundle, which names
/// the folder as it is read; the refusal never says that no template has the name.
#[test]
fn a_bare_name_whose_folder_is_a_broken_bundle_gets_the_bundles_reason() {
    let fx = repo_fixture();
    let (_tmp, bundle) = recon_bundle();
    std::fs::remove_file(bundle.join("scripts/tests/test_note.py")).unwrap();
    let bundles = bundle.parent().unwrap().to_path_buf();
    let out = new_in_dir(&fx, &bundles, &["recon", "recon", "--title", "Recon"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert_eq!(
        shown,
        "NOT DONE — the bundle ./recon is broken: the verb `note` has no test; add scripts/tests/test_note.py\n"
    );
    assert!(!fx.root.join("docs/boxes/recon").exists());
    assert!(scripts_folders(&fx).is_empty());
}

/// A name that no template has, where the working directory holds no folder of that name with a
/// `readme.md`, is refused as it always was: the reason and the list of templates.
#[test]
fn box_new_of_a_name_with_no_template_and_no_folder_is_refused_as_before() {
    let fx = repo_fixture();
    let plain =
        "NOT DONE — no template named \"recon\"; the templates are: adr, constitution, issues, laws, memory, residuals, rulings, runtime, scratch, worklog\n";
    // No folder of that name.
    let tmp = tempfile::tempdir().unwrap();
    let out = new_in_dir(&fx, tmp.path(), &["recon", "recon", "--title", "Recon"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(text(&out.stdout), plain);
    // A folder of that name with no `readme.md` in it.
    std::fs::create_dir_all(tmp.path().join("recon")).unwrap();
    std::fs::create_dir_all(tmp.path().join("recon/scripts")).unwrap();
    std::fs::write(tmp.path().join("recon/scripts/note.py"), BUNDLE_NOTE_PY).unwrap();
    let out = new_in_dir(&fx, tmp.path(), &["recon", "recon", "--title", "Recon"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(text(&out.stdout), plain);
    assert!(!fx.root.join("docs/boxes").exists());
    assert!(scripts_folders(&fx).is_empty());
}

/// A folder of the templates folder with no `readme.md`, named like a built-in, claims the name:
/// the list shows it as broken and offers no `worklog`, and the make refuses with the reason.
#[test]
fn a_template_folder_without_a_readme_named_like_a_builtin_is_refused_with_the_reason() {
    let fx = repo_fixture();
    let folder = fx.root.join(".codescout/box/templates/worklog");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(folder.join("scripts")).unwrap();
    std::fs::write(folder.join("scripts/note.py"), BUNDLE_NOTE_PY).unwrap();
    let list = boxed(&fx, &["new"]);
    let shown = text(&list.stdout);
    assert_eq!(list.status.code(), Some(0), "{shown}");
    assert!(
        !shown
            .lines()
            .any(|l| l.trim_start().starts_with("worklog ")),
        "worklog is offered beside its folder without a readme: {shown}"
    );
    assert!(
        shown.contains("broken: worklog/: .codescout/box/templates/worklog/ has no readme.md; add .codescout/box/templates/worklog/readme.md, or move the folder out of .codescout/box/templates\n"),
        "{shown}"
    );
    let out = boxed(&fx, &["new", "worklog", "k", "--title", "K"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        text(&out.stdout),
        "NOT DONE — the template worklog is broken (worklog/): .codescout/box/templates/worklog/ has no readme.md; add .codescout/box/templates/worklog/readme.md, or move the folder out of .codescout/box/templates\n"
    );
    assert!(!fx.root.join("docs/boxes").exists());
}

#[test]
fn box_new_from_a_path_written_another_way_is_the_same_bundle() {
    let (_tmp, bundle) = recon_bundle();
    let bundles = bundle.parent().unwrap().to_path_buf();
    std::os::unix::fs::symlink(&bundle, bundles.join("to-recon")).unwrap();
    let with_slash = format!("{}/", bundle.display());
    let linked = bundles.join("to-recon").display().to_string();
    for (what, arg) in [
        ("the absolute path", bundle.display().to_string()),
        ("a trailing slash", with_slash),
        ("a link to the folder", linked),
        ("a dot and a trailing slash", "./recon/".to_string()),
        (
            "a path with dots",
            "../bundles/./recon/../recon".to_string(),
        ),
    ] {
        let fx = repo_fixture();
        opt_in(&fx);
        let out = new_in_dir(&fx, &bundles, &[&arg, "recon/recon", "--title", "Recon"]);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{what}: {shown}");
        assert!(
            shown.starts_with(&format!("created {RECON_README} from template recon\n")),
            "{what}: {shown}"
        );
        let readme = std::fs::read_to_string(fx.root.join(RECON_README)).unwrap();
        assert!(readme.contains("template: recon\n"), "{what}: {readme}");
        assert!(fx.root.join(RECON_NOTE).is_file(), "{what}");
    }
}

#[test]
fn a_relative_path_is_read_from_the_folder_inside_the_repository_the_call_runs_in() {
    let fx = repo_fixture();
    opt_in(&fx);
    let sub = fx.root.join("sub/deeper");
    std::fs::create_dir_all(&sub).unwrap();
    // The folder of the bundle is not the key of the box: a readme in the repository has its key.
    bundle_in(&fx.root.join("sub"), "local-recon");
    let out = boxed_at(
        &fx,
        &sub,
        None,
        &["new", "../local-recon", "mine/mine", "--title", "Mine"],
    );
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(
        fx.root
            .join("docs/boxes/mine/mine/scripts/note.py")
            .is_file(),
        "{shown}"
    );
    let readme = std::fs::read_to_string(fx.root.join("docs/boxes/mine/mine/readme.md")).unwrap();
    assert!(readme.contains("template: local-recon\n"), "{readme}");
    // The call ran in a subfolder: the commit line names the repository.
    assert!(shown.contains("git -C "), "{shown}");
}

#[test]
fn box_new_from_a_path_refuses_a_name_clash_and_writes_nothing() {
    let fx = repo_fixture();
    let tmp = tempfile::tempdir().unwrap();
    // A built-in name always clashes.
    let worklog = bundle_in(tmp.path(), "worklog");
    // A repository template clashes when the bundle is another folder.
    let adr_repo = fx.root.join(".codescout/box/templates/adr");
    std::fs::create_dir_all(&adr_repo).unwrap();
    std::fs::write(adr_repo.join("readme.md"), ADR_README).unwrap();
    let adr_other = bundle_in(&tmp.path().join("other"), "adr");
    for dir in [worklog, adr_other] {
        let out = new_recon(&fx, &dir);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{shown}");
        assert!(
            shown.starts_with("NOT DONE — ")
                && shown.contains("; rename the bundle folder")
                && shown.lines().count() == 1,
            "{shown}"
        );
        assert!(!fx.root.join("docs/boxes").exists(), "{shown}");
        assert!(scripts_folders(&fx).is_empty(), "{shown}");
    }
}

#[test]
fn box_new_by_path_to_the_repositorys_own_template_is_not_a_clash() {
    for arg in [
        ".codescout/box/templates/adr",
        "./.codescout/box/templates/adr/",
    ] {
        let fx = repo_fixture();
        opt_in(&fx);
        let adr = fx.root.join(".codescout/box/templates/adr");
        std::fs::create_dir_all(&adr).unwrap();
        // A fixture readme with no `box:` key: a bare name is box and collection both.
        std::fs::write(adr.join("readme.md"), NO_BOX_README).unwrap();
        let out = boxed(&fx, &["new", arg, "k", "--title", "K"]);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{arg}: {shown}");
        let readme = std::fs::read_to_string(fx.root.join("docs/boxes/k/k/readme.md"))
            .unwrap_or_else(|e| panic!("{arg}: {e}: {shown}"));
        assert!(readme.contains("template: adr\n"), "{arg}: {readme}");
    }
}

#[test]
fn box_new_from_a_path_refuses_a_path_that_is_no_template_folder_and_writes_nothing() {
    let fx = repo_fixture();
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("a-file");
    std::fs::write(&file, "x").unwrap();
    let missing = tmp.path().join("nowhere");
    let empty = tmp.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    for arg in [file, missing, empty] {
        let out = new_recon(&fx, &arg);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{arg:?}: {shown}");
        assert!(
            shown.starts_with("NOT DONE — ") && shown.lines().count() == 1 && shown.contains("; "),
            "{arg:?}: {shown}"
        );
        assert!(!fx.root.join("docs/boxes").exists(), "{shown}");
        assert!(scripts_folders(&fx).is_empty(), "{shown}");
    }
}

#[test]
fn box_new_from_a_path_refuses_a_verb_without_a_test_and_writes_nothing() {
    let fx = repo_fixture();
    let (_tmp, bundle) = recon_bundle();
    std::fs::remove_file(bundle.join("scripts/tests/test_note.py")).unwrap();
    let out = new_recon(&fx, &bundle);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with("NOT DONE — ") && shown.contains("note") && shown.contains("; "),
        "{shown}"
    );
    assert!(!fx.root.join("docs/boxes").exists(), "{shown}");
    assert!(scripts_folders(&fx).is_empty(), "{shown}");
}

// A file where a copy would write sits in the collection folder, so the make refuses the folder as
// taken before it looks at the destinations of the copy.
#[test]
fn box_new_refuses_before_writing_when_a_file_of_the_copy_exists() {
    for planted in [RECON_NOTE, RECON_TEST] {
        let fx = repo_fixture();
        let (_tmp, bundle) = recon_bundle();
        let path = fx.root.join(planted);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "mine\n").unwrap();
        let before = porcelain(&fx);
        let out = new_recon(&fx, &bundle);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{planted}: {shown}");
        assert!(
            shown.starts_with("NOT DONE — ")
                && shown.contains("docs/boxes/recon/recon holds files")
                && shown.contains("; ")
                && shown.lines().count() == 1,
            "{planted}: {shown}"
        );
        assert!(!fx.root.join(RECON_README).exists(), "{shown}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine\n");
        assert_eq!(
            porcelain(&fx),
            before,
            "{planted}: the refusal wrote nothing"
        );
        assert_eq!(
            files_under(&fx.root.join("docs/boxes/recon/recon/scripts")),
            [path],
            "{planted}: nothing else was copied"
        );
    }
}

/// Every path under `dir` (folders too), sorted; none when `dir` is not there.
fn entries_under(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.file_type().unwrap().is_dir() {
                stack.push(entry.path());
            }
            found.push(entry.path());
        }
    }
    found.sort();
    found
}

/// A link among the folders the copy goes through is refused, whether it points outside the
/// repository (the copy would write there) or into another folder of it, and nothing is written.
/// A link in the collection folder or below it makes that folder taken, refused before the copy.
#[test]
fn box_new_refuses_a_link_among_the_folders_of_the_copy_and_writes_nothing() {
    use std::os::unix::fs::symlink;
    for link_rel in ["docs", "docs/boxes", "docs/boxes/recon"] {
        for outside in [true, false] {
            let fx = repo_fixture();
            let (_tmp, bundle) = recon_bundle();
            let away = tempfile::tempdir().unwrap();
            let target = if outside {
                away.path().join("target")
            } else {
                fx.root.join("elsewhere")
            };
            let link = fx.root.join(link_rel);
            std::fs::create_dir_all(&target).unwrap();
            std::fs::write(target.join("sentinel.py"), "mine\n").unwrap();
            std::fs::create_dir_all(link.parent().unwrap()).unwrap();
            symlink(&target, &link).unwrap();
            let before = entries_under(&target);
            let out = new_recon(&fx, &bundle);
            let shown = text(&out.stdout);
            let case = format!("{link_rel} outside={outside}: {shown}");
            assert_eq!(out.status.code(), Some(2), "{case}");
            assert!(
                shown.starts_with("NOT DONE — ")
                    && shown.contains(&format!("{link_rel} is a link"))
                    && shown.contains("; replace the link with the folder itself")
                    && shown.lines().count() == 1,
                "{case}"
            );
            assert!(!fx.root.join("docs/boxes/recon/recon").exists(), "{case}");
            let after = entries_under(&target);
            let wrote = |names: &[std::path::PathBuf]| {
                names
                    .iter()
                    .filter(|p| {
                        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                        matches!(name, "note.py" | "test_note.py" | "recon" | "tests")
                    })
                    .count()
            };
            assert_eq!(
                wrote(&after),
                wrote(&before),
                "{case}: the copy wrote through the link"
            );
            assert_eq!(
                after, before,
                "{case}: the folder the link points at is untouched"
            );
        }
    }
}

/// A repeat of a make refuses with the box that is there named, before any copy: the verbs of
/// the first box are not moved, copied or removed.
#[test]
fn a_repeated_make_of_a_bundle_with_verbs_is_refused_and_changes_nothing() {
    let fx = repo_fixture();
    opt_in(&fx);
    let (_tmp, bundle) = recon_bundle();
    let first = new_recon(&fx, &bundle);
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stdout));
    let snapshot = |fx: &Fixture| {
        let all = entries_under(&fx.root.join("docs"));
        let bytes: Vec<Vec<u8>> = [RECON_README, RECON_NOTE, RECON_TEST]
            .iter()
            .map(|p| std::fs::read(fx.root.join(p)).unwrap())
            .collect();
        (all, bytes)
    };
    let before = snapshot(&fx);
    let out = new_recon(&fx, &bundle);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with("NOT DONE — the collection recon/recon exists")
            && shown.contains("; give another name")
            && !shown.contains("move")
            && shown.lines().count() == 1,
        "{shown}"
    );
    assert_eq!(snapshot(&fx), before, "the refused repeat changed nothing");
}

/// The brief's core rule: the readme goes last. A copy that fails after the checks passed leaves
/// no readme, no box folder and no verb: a call of the door before the copy would leave a readme.
#[test]
fn a_copy_that_fails_after_the_checks_leaves_no_box_and_no_verb() {
    let fx = repo_fixture();
    let (_tmp, bundle) = recon_bundle();
    // A file stands where the folder of the box `recon` goes: no check of the make looks at it, and
    // the copy cannot make the collection's `scripts/` folder below it.
    std::fs::create_dir_all(fx.root.join("docs/boxes")).unwrap();
    std::fs::write(fx.root.join("docs/boxes/recon"), "a file\n").unwrap();
    let out = new_recon(&fx, &bundle);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with("NOT DONE — cannot copy scripts/note.py")
            && shown.contains("; ")
            && shown.lines().count() == 1,
        "{shown}"
    );
    assert!(!fx.root.join(RECON_README).exists(), "no readme: {shown}");
    assert!(scripts_folders(&fx).is_empty(), "no verb: {shown}");
    assert_eq!(
        std::fs::read_to_string(fx.root.join("docs/boxes/recon")).unwrap(),
        "a file\n"
    );
}

/// A document elsewhere holds the key `recon`, the key of the box readme the make writes at
/// `docs/boxes/recon/readme.md`. The checks before the copy pass (the collection readme's key is
/// `recon-recon`), and only the door, which checks the box readme's key, refuses it, after the
/// copy. The copy is undone, and nothing else is written.
#[test]
fn a_door_refusal_after_the_copy_leaves_nothing_behind() {
    let fx = repo_fixture();
    opt_in(&fx);
    let (_tmp, bundle) = recon_bundle();
    let holder = fx.root.join("docs/notes/recon.md");
    std::fs::create_dir_all(holder.parent().unwrap()).unwrap();
    std::fs::write(&holder, "# Recon notes\n").unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "recon"]);

    let out = new_recon(&fx, &bundle);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with("NOT DONE — ")
            && shown.contains("repository-wide")
            && shown.contains("docs/notes/recon.md"),
        "the door refused the box readme, after the copy: {shown}"
    );
    assert!(!fx.root.join(RECON_NOTE).exists(), "{shown}");
    assert!(!fx.root.join(RECON_TEST).exists(), "{shown}");
    assert_eq!(
        porcelain_without_the_lock(&fx),
        "",
        "the refused make changed nothing"
    );
    assert!(!fx.root.join("docs/boxes/recon").exists());
}

/// A refusal after the copy (the door refuses the box readme) also removes the folders the make
/// created, and only those.
#[test]
fn a_door_refusal_after_the_copy_removes_the_folders_it_made() {
    let fx = repo_fixture();
    opt_in(&fx);
    let (_tmp, bundle) = recon_bundle();
    let holder = fx.root.join("docs/notes/recon.md");
    std::fs::create_dir_all(holder.parent().unwrap()).unwrap();
    std::fs::write(&holder, "# Recon notes\n").unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "recon"]);
    assert!(scripts_folders(&fx).is_empty());
    let out = new_recon(&fx, &bundle);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.contains("repository-wide"),
        "the door refused: {shown}"
    );
    assert!(
        scripts_folders(&fx).is_empty(),
        "the folders the make created are gone: {shown}"
    );
    assert!(fx.root.join(".codescout").is_dir());
    assert_eq!(porcelain_without_the_lock(&fx), "");
}

/// [`porcelain`] without the write lock the door takes (`.codescout/write.lock*`), which is no
/// file of the make.
fn porcelain_without_the_lock(fx: &Fixture) -> String {
    porcelain(fx)
        .lines()
        .filter(|l| !l.starts_with("?? .codescout/write.lock"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn box_new_says_when_a_bundle_has_no_version() {
    let fx = repo_fixture();
    opt_in(&fx);
    let (_tmp, bundle) = recon_bundle();
    let readme = std::fs::read_to_string(bundle.join("readme.md")).unwrap();
    assert!(readme.contains("version: 1\n"));
    std::fs::write(bundle.join("readme.md"), readme.replace("version: 1\n", "")).unwrap();
    let out = new_recon(&fx, &bundle);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    let notes: Vec<&str> = shown.lines().filter(|l| l.starts_with("note: ")).collect();
    assert_eq!(notes.len(), 1, "{shown}");
    assert!(
        notes[0].contains("no version") && notes[0].contains("taken as 1"),
        "{shown}"
    );
    let readme = std::fs::read_to_string(fx.root.join(RECON_README)).unwrap();
    assert!(readme.contains("template_version: 1\n"), "{readme}");
}

#[test]
fn box_new_names_at_most_five_files_a_bundle_leaves_out() {
    let fx = repo_fixture();
    opt_in(&fx);
    let (_tmp, bundle) = recon_bundle();
    for n in 1..=7 {
        std::fs::write(bundle.join(format!("notes-{n}.txt")), "x").unwrap();
    }
    let out = new_recon(&fx, &bundle);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    let notes: Vec<&str> = shown.lines().filter(|l| l.starts_with("note: ")).collect();
    assert_eq!(notes.len(), 1, "{shown}");
    assert!(
        notes[0].contains("notes-1.txt")
            && notes[0].contains("notes-5.txt")
            && !notes[0].contains("notes-6.txt")
            && notes[0].ends_with("and 2 more"),
        "{shown}"
    );
    assert!(!fx
        .root
        .join("docs/boxes/recon/recon/scripts/notes-1.txt")
        .exists());
}

#[test]
fn box_new_json_names_the_verbs_and_the_files_it_copied() {
    let fx = repo_fixture();
    opt_in(&fx);
    let (_tmp, bundle) = recon_bundle();
    let out = boxed(
        &fx,
        &[
            "new",
            bundle.to_str().unwrap(),
            "recon/recon",
            "--title",
            "Recon",
            "--json",
        ],
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{v}");
    assert_eq!(v["verbs"], serde_json::json!(["note"]), "{v}");
    assert_eq!(
        v["files"],
        serde_json::json!([RECON_NOTE, RECON_TEST]),
        "{v}"
    );
    assert_eq!(v["template"], "recon", "{v}");
    // A template with no verbs has neither key.
    let fx = repo_fixture();
    let out = boxed(&fx, &["new", "worklog", "w/w", "--title", "W", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v.get("verbs").is_none() && v.get("files").is_none(), "{v}");
}

#[test]
fn box_new_lists_a_broken_template_by_its_entry() {
    let fx = repo_fixture();
    let dir = fx.root.join(".codescout/box/templates/broken");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("readme.md"), "no frontmatter\n").unwrap();
    let out = boxed(&fx, &["new", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["broken"][0]["entry"], "broken/", "{v}");
    assert!(v["broken"][0].get("file").is_none(), "{v}");
}

/// The refusal about a key that a template file holds is one `hint` key under `--json`.
#[test]
fn the_key_space_hint_is_a_json_key_under_json() {
    let fx = repo_fixture();
    opt_in(&fx);
    singleton_notes_template(&fx);
    let out = boxed(&fx, &["new", "notes", "--title", "N", "--json"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    let v: serde_json::Value = serde_json::from_str(shown.trim()).unwrap();
    assert_eq!(v["done"], false, "{v}");
    assert!(
        v["not_done"]
            .as_str()
            .unwrap()
            .contains(".codescout/box/templates/notes/readme.md"),
        "{v}"
    );
    assert_eq!(
        v["hint"],
        "list .codescout/box/templates under exclude in .codescout/key-space.toml: a template file is not a document, and commit that file together with the new box",
        "{v}"
    );
}

/// A title with `{title}`, quotes and `$HOME` is written as typed: the parsed `title:` and the
/// heading of the body on disk hold exactly that text, with no second expansion.
#[test]
fn a_title_with_braces_quotes_and_a_dollar_is_written_as_typed() {
    let fx = repo_fixture();
    opt_in(&fx);
    let title = "A {title} of \"quotes\" and $HOME";
    let out = boxed(&fx, &["new", "worklog", "tt/tt", "--title", title]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let readme = std::fs::read_to_string(fx.root.join("docs/boxes/tt/tt/readme.md")).unwrap();
    let mut parts = readme.splitn(3, "---\n");
    assert_eq!(parts.next(), Some(""), "{readme}");
    let front: serde_json::Value = serde_yml::from_str(parts.next().unwrap()).unwrap();
    assert_eq!(front["title"], title, "{readme}");
    assert!(
        parts
            .next()
            .unwrap()
            .lines()
            .any(|l| l == format!("# {title}")),
        "{readme}"
    );
}

const NOTES_README: &str = "docs/boxes/notes/notes/readme.md";
const NOTES_BOX_README: &str = "docs/boxes/notes/readme.md";
const KEY_SPACE_TOML: &str = ".codescout/key-space.toml";
const EXCLUDES_TEMPLATES: &str = "exclude = [\".codescout/box/templates\"]\n";

/// A repository with the singleton template `notes` committed, and the key-space file in one of
/// three states: `"clean"` (committed, with the template folder excluded), `"modified"` (committed
/// with an empty `exclude`, then edited to exclude the folder, not committed) or `"untracked"`.
fn notes_repo_with_key_space(state: &str) -> Fixture {
    let fx = repo_fixture();
    singleton_notes_template(&fx);
    let key_space = fx.root.join(KEY_SPACE_TOML);
    match state {
        "clean" => std::fs::write(&key_space, EXCLUDES_TEMPLATES).unwrap(),
        "modified" => std::fs::write(&key_space, "exclude = []\n").unwrap(),
        _ => {}
    }
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "templates"]);
    match state {
        "modified" | "untracked" => std::fs::write(&key_space, EXCLUDES_TEMPLATES).unwrap(),
        _ => {}
    }
    fx
}

/// The `commit it:` block of a make that names the key-space file too, or only the box.
#[test]
fn the_commit_line_names_the_key_space_file_when_it_is_not_committed() {
    let only_box = format!(
        "created {NOTES_README} from template notes\n\
         made the box notes (title \"Notes\"); change its title in {NOTES_BOX_README}\n\
         open it:    codescout box notes\n\
         commit it:  git add {NOTES_BOX_README} {NOTES_README}\n\
         \x20           git commit -m \"docs(trackers): the box notes, made from the template notes\" -- {NOTES_BOX_README} {NOTES_README}\n\
         note: the template notes has no version; taken as 1\n"
    );
    let with_key_space = format!(
        "created {NOTES_README} from template notes\n\
         made the box notes (title \"Notes\"); change its title in {NOTES_BOX_README}\n\
         open it:    codescout box notes\n\
         commit it:  git add {NOTES_BOX_README} {NOTES_README} {KEY_SPACE_TOML}\n\
         \x20           git commit -m \"docs(trackers): the box notes, made from the template notes\" -- {NOTES_BOX_README} {NOTES_README} {KEY_SPACE_TOML}\n\
         note: the template notes has no version; taken as 1\n"
    );
    for (state, want) in [
        ("clean", &only_box),
        ("modified", &with_key_space),
        ("untracked", &with_key_space),
    ] {
        let fx = notes_repo_with_key_space(state);
        opt_in(&fx);
        with_skeleton(&fx);
        let out = boxed(&fx, &["new", "notes", "--title", "N"]);
        assert_eq!(out.status.code(), Some(0), "{state}: {}", text(&out.stdout));
        assert_eq!(&text(&out.stdout), want, "{state}");
    }
}

#[test]
fn json_names_the_key_space_file_only_when_it_is_not_committed() {
    for (state, also) in [("clean", None), ("modified", Some(KEY_SPACE_TOML))] {
        let fx = notes_repo_with_key_space(state);
        opt_in(&fx);
        let out = boxed(&fx, &["new", "notes", "--title", "N", "--json"]);
        assert_eq!(out.status.code(), Some(0), "{state}: {}", text(&out.stdout));
        let v: serde_json::Value = serde_json::from_str(text(&out.stdout).trim()).unwrap();
        assert_eq!(v["done"], true, "{state}");
        assert!(
            v.get("root").is_none(),
            "from the root there is no `root`: {v}"
        );
        match also {
            Some(path) => assert_eq!(v["also_commit"], serde_json::json!([path]), "{state}"),
            None => assert!(v.get("also_commit").is_none(), "{state}: {v}"),
        }
    }
}

/// The printed commit passes the key gate, and a commit of the readme alone does not: the gate
/// reads the key-space file from the index, so an edit that is not in the commit does not count.
/// (`codescout key-gate --staged`, in process, over the index after the printed `git add`.)
#[test]
fn the_printed_commit_passes_the_key_gate_and_the_readme_alone_does_not() {
    let gate = |fx: &Fixture| {
        codescout::cli::key_gate::evaluate(
            &codescout::cli::key_gate::KeyGateArgs {
                project: Some(fx.root.clone()),
                staged: true,
                json: false,
            },
            &fx.root,
        )
    };
    let fx = notes_repo_with_key_space("modified");
    opt_in(&fx);
    let out = boxed(&fx, &["new", "notes", "--title", "N"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    let printed: Vec<&str> = shown
        .lines()
        .find_map(|l| l.strip_prefix("commit it:  git add "))
        .expect("a commit line")
        .split_whitespace()
        .collect();
    assert_eq!(printed, [NOTES_BOX_README, NOTES_README, KEY_SPACE_TOML]);

    // Control: the two readmes alone, the key-space edit left out of the index: the box readme
    // `notes` clashes with the template file `.codescout/box/templates/notes/readme.md`.
    git(&fx.root, &["add", "--", NOTES_BOX_README, NOTES_README]);
    let alone = gate(&fx);
    assert_eq!(alone.code, 1, "{}", alone.stdout);

    // What the line prints.
    let mut add = vec!["add", "--"];
    add.extend(&printed);
    git(&fx.root, &add);
    let printed_commit = gate(&fx);
    assert_eq!(printed_commit.code, 0, "{}", printed_commit.stdout);
}

#[test]
fn new_from_a_subdirectory_lands_in_the_repository_root_and_json_is_one_object() {
    let fx = repo_fixture();
    opt_in(&fx);
    let sub = fx.root.join("src/deep");
    std::fs::create_dir_all(&sub).unwrap();
    let out = boxed_at(
        &fx,
        &sub,
        None,
        &[
            "new",
            "worklog",
            "from-sub/from-sub",
            "--title",
            "T",
            "--json",
        ],
    );
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    let v: serde_json::Value = serde_json::from_str(shown.trim()).unwrap();
    assert_eq!(v["done"], true);
    assert_eq!(v["address"], "from-sub/from-sub");
    assert!(v.get("key").is_none(), "{v}");
    assert_eq!(
        v["made_box"]["rel_path"], "docs/boxes/from-sub/readme.md",
        "{v}"
    );
    assert_eq!(v["rel_path"], "docs/boxes/from-sub/from-sub/readme.md");
    assert_eq!(v["template"], "worklog");
    assert_eq!(
        v["root"],
        fx.root.canonicalize().unwrap().to_str().unwrap(),
        "from a subfolder the object names the root: {v}"
    );
    assert!(fx
        .root
        .join("docs/boxes/from-sub/from-sub/readme.md")
        .is_file());
    assert!(!sub.join("docs").exists());
}

#[test]
fn a_refusal_under_json_is_one_not_done_object() {
    let fx = repo_fixture();
    let out = boxed(
        &fx,
        &["new", "worklog", "new/new", "--title", "T", "--json"],
    );
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stdout));
    let v: serde_json::Value = serde_json::from_str(text(&out.stdout).trim()).unwrap();
    assert_eq!(v["done"], false);
    assert_eq!(
        v["not_done"].as_str().unwrap(),
        "the box name \"new\" is reserved (at, batched, changes, decisions, flush, graph, help, merge-entry, migrate, mv, new, relayout, scratch, scripts, target, timeline); give another name",
        "{v}"
    );
}

// mutation: route a help request of `new` to the make, as `new worklog x --title T -h`.
//
// `-h`/`--help` after the key and `--title T` would be refused by `parse_args` (unknown flag) if
// they reached the make, so for them the exit code and the stdout are the guard; no folder is made
// either way. The case where the folder is the guard is `x --title -h`, in its own test below.
#[test]
fn every_way_to_ask_for_the_help_of_new_after_its_arguments_makes_nothing() {
    let fx = repo_fixture();
    for tail in [
        &["x", "--title", "T", "-h"][..],
        &["x", "--title", "T", "--help"],
    ] {
        let mut args = vec!["new", "worklog"];
        args.extend_from_slice(tail);
        let out = boxed(&fx, &args);
        assert!(
            !fx.root.join("docs/boxes/x/x").exists(),
            "{tail:?} made a box"
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "{tail:?}: {}",
            text(&out.stdout)
        );
        assert_eq!(
            text(&out.stdout),
            codescout::cli::boxes::new::NEW_USAGE,
            "{tail:?}"
        );
    }
    assert!(!fx.root.join("docs/boxes").exists());
}

// mutation: `is_make` without `!new_asks_for_help(args)`. Here `-h` is the VALUE of `--title`, so a
// make that ignores the help request takes it as the title and makes the box `x`: the folder
// assertion comes first, so it is the one that fails.
#[test]
fn a_help_flag_in_the_place_of_the_title_value_makes_nothing() {
    let fx = repo_fixture();
    let out = boxed(&fx, &["new", "worklog", "x", "--title", "-h"]);
    assert!(
        !fx.root.join("docs/boxes/x/x").exists(),
        "`-h` was taken as the title and made the box x"
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    assert_eq!(text(&out.stdout), codescout::cli::boxes::new::NEW_USAGE);
    assert!(!fx.root.join("docs/boxes").exists());
}

#[test]
fn a_make_leaves_one_call_box_row_and_the_doors_own_call_doc_row() {
    let fx = repo_fixture();
    opt_in(&fx);
    with_skeleton(&fx);
    with_usage_db(&fx);
    let out = boxed_in(
        &fx,
        Some("sess-new"),
        &["new", "worklog", "my-stream", "--title", "My stream"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 1, "one call:box row for one make: {rows:?}");
    assert_eq!(rows[0].outcome, "success", "{:?}", rows[0]);
    assert_eq!(rows[0].error_msg, None, "{:?}", rows[0]);
    assert_eq!(rows[0].cc_session_id.as_deref(), Some("sess-new"));
    assert_eq!(
        rows[0].input,
        serde_json::json!({
            "key": null,
            "verb": "new",
            "args": ["worklog", "my-stream", "--title", "My stream"],
        }),
        "{:?}",
        rows[0]
    );
    assert_eq!(
        rows_of(&fx, "call:doc"),
        2,
        "the door's own rows are there too: the box readme and the collection readme"
    );
    // A refused make is one error row naming the reason, and the door writes no row for it.
    let refused = boxed_in(
        &fx,
        Some("sess-new"),
        &["new", "worklog", "help", "--title", "T"],
    );
    let reason = text(&refused.stdout);
    assert_eq!(refused.status.code(), Some(2), "{reason}");
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(
        rows_of(&fx, "call:doc"),
        2,
        "a make refused before the door writes no further door row"
    );
    assert_eq!(rows[1].outcome, "error", "{:?}", rows[1]);
    let reason = reason.trim_end().strip_prefix("NOT DONE — ").unwrap();
    assert_eq!(
        rows[1].error_msg.as_deref(),
        Some(format!("exit code 2: {reason}").as_str()),
        "{:?}",
        rows[1]
    );
}

// ---- an entry file that is not UTF-8 -------------------------------------------------------------

/// `codescout call doc <input> --project <root>` in the fixture, with the state of `boxed`.
fn door(fx: &Fixture, input: &serde_json::Value) -> Output {
    door_in(fx, &fx.root, input)
}

/// [`door`] against the checkout `root`, with the fixture's state.
fn door_in(fx: &Fixture, root: &std::path::Path, input: &serde_json::Value) -> Output {
    Command::new(env!("CARGO_BIN_EXE_codescout"))
        .args(["call", "doc", &input.to_string(), "--project"])
        .arg(root)
        .env("XDG_STATE_HOME", fx.state.path())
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
        .env_remove("CODESCOUT_SESSION_ID")
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .env_remove("ANTIGRAVITY_AGENT")
        .env_remove("ANTIGRAVITY_CONVERSATION_ID")
        .env_remove("ANTIGRAVITY_SOURCE_METADATA")
        .env_remove("CODEX_SESSION_ID")
        .env_remove("CODEX_THREAD_ID")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap()
}

// mutation: make `list`, `show` or `check` load the box with the strict loader (the whole box is
// refused for one bad file), or make `doc create` load it with the lenient one (a writer that
// cannot see a file cannot check key uniqueness).
#[test]
fn a_file_that_is_not_utf8_does_not_close_the_box_to_readers_and_writers_stay_strict() {
    let fx = fixture();
    opt_in(&fx);
    let dir = fx.root.join("docs/boxes/l/l");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("readme.md"), LEDGER).unwrap();
    std::fs::write(
        dir.join("good.md"),
        "---\nentry_kind: f\ntitle: Good one\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-11-10\nlog:\n- 2026-11-10 open created codescout:a\n---\nGood body.\n",
    )
    .unwrap();
    std::fs::write(dir.join("bad.md"), [0xffu8, 0xfe, b'\n']).unwrap();
    let files_before = {
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    assert_eq!(files_before, ["bad.md", "good.md", "readme.md"]);

    let out = boxed(&fx, &["l", "list"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert!(
        stdout.contains("good"),
        "the readable entry is listed: {stdout}"
    );
    assert!(stdout.contains("1 file not read:"), "{stdout}");
    assert!(
        stdout.contains("docs/boxes/l/l/bad.md: "),
        "the file and its reason: {stdout}"
    );

    let out = boxed(&fx, &["l", "check"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}{}", text(&out.stderr));
    assert!(
        stdout.contains("- docs/boxes/l/l/bad.md: not read: "),
        "{stdout}"
    );

    let out = boxed(&fx, &["l", "show", "good", "--full"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert!(stdout.contains("Good body."), "{stdout}");

    let out = boxed(&fx, &["l"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(
        stdout.contains("1 file not read: docs/boxes/l/l/bad.md\n"),
        "{stdout}"
    );

    // A writer reads the whole folder: it refuses, names the file, and writes nothing.
    let out = door(
        &fx,
        &serde_json::json!({"action": "create", "collection": "l", "kind": "f", "title": "Another"}),
    );
    let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert_ne!(out.status.code(), Some(0), "{said}");
    assert!(
        said.contains("bad.md"),
        "the refusal names the file: {said}"
    );
    let mut files_after: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    files_after.sort();
    assert_eq!(files_after, files_before, "nothing was written");
}

// ---- `decisions` and `timeline` ----------------------------------------------------------------

use codescout::librarian::lifecycle::anchor::{hash_text, parse_target, target_text};

/// A box that holds decisions: a decision ends as `superseded` or `dropped`, or is carried out as `done`.
const DECISION_BOX: &str = "---\ntitle: D\nlifetime: ledger\nentry_kinds: [decision]\nstatuses: {open: open, done: terminal, superseded: terminal, dropped: terminal}\ninitial_status: open\n---\nBody.\n";

const LIB_RS: &str = "pub fn alpha() -> u32 {\n    1\n}\n\npub fn beta() -> u32 {\n    2\n}\n";

fn put(fx: &Fixture, rel: &str, text: &str) {
    let path = fx.root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A decision file: `extra` is more frontmatter lines (newline-terminated).
fn decision_file(title: &str, status: &str, created: &str, extra: &str, body: &str) -> String {
    format!(
        "---\nentry_kind: decision\ntitle: {title}\nstatus: {status}\nstatus_since: {created}\ncreated: {created}\n{extra}---\n{body}\n"
    )
}

/// The frontmatter block that anchors `target` of `source` as it is.
fn anchors_of(source: &str, target: &str) -> String {
    let hash = hash_text(&target_text(source, &parse_target(target).unwrap()).unwrap());
    format!("anchors:\n  - \"{target} sha256:{hash}\"\n")
}

/// The frontmatter of a decision superseded on `on`, created on `created`.
fn superseded_on(created: &str, on: &str) -> String {
    format!(
        "closed: {on}\nlog:\n  - \"{created} open created me\"\n  - \"{on} open -> superseded me\"\n"
    )
}

/// Opts the checkout in to the derived index (the committed root `.gitignore` line): a `doc` write
/// needs it (E7c-1). Keeps the `.hidden/` line a box `new` would otherwise add, and commits both.
fn opt_in(fx: &Fixture) {
    opt_in_with(fx, ".hidden/\n/.codescout/derived.db*\n");
}

/// [`opt_in`] with the committed `.gitignore` text `gitignore`, which holds the opt-in line.
fn opt_in_with(fx: &Fixture, gitignore: &str) {
    // Already opted in: the committed `.gitignore` holds the line.
    let committed = Command::new("git")
        .arg("-C")
        .arg(&fx.root)
        .args(["show", "HEAD:.gitignore"])
        .output()
        .unwrap();
    if committed.status.success()
        && String::from_utf8_lossy(&committed.stdout)
            .lines()
            .any(|l| l.trim_end() == "/.codescout/derived.db*")
    {
        return;
    }
    // `fixture()` marks its root with an empty `.git` directory: make it a repository.
    if !fx.root.join(".git/HEAD").exists() {
        std::fs::remove_dir_all(fx.root.join(".git")).unwrap();
        git(&fx.root, &["init", "-q"]);
    }
    std::fs::write(fx.root.join(".gitignore"), gitignore).unwrap();
    // Model a checkout whose CodeScout activation already excluded the local locks.
    // Keep those rules separate from the committed opt-in line.
    let exclude = fx.root.join(".git/info/exclude");
    std::fs::create_dir_all(exclude.parent().unwrap()).unwrap();
    std::fs::write(
        &exclude,
        "/.codescout/checkout.lock*\n/.codescout/write.lock*\n",
    )
    .unwrap();
    git(&fx.root, &["add", ".gitignore"]);
    git(
        &fx.root,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            "opt in",
        ],
    );
}

fn commit_all(fx: &Fixture) {
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "state"]);
}

/// The box `l` with three decisions, committed: one fresh (anchored on `alpha`), one anchored on
/// `beta`, and one superseded on 2026-11-10 (created 2026-11-03).
fn decisions_repo() -> Fixture {
    let fx = repo_fixture();
    put(&fx, "src/lib.rs", LIB_RS);
    put(&fx, "docs/boxes/l/l/readme.md", DECISION_BOX);
    put(
        &fx,
        "docs/boxes/l/l/2026-11-01-fresh.md",
        &decision_file(
            "Fresh one",
            "open",
            "2026-11-01",
            &anchors_of(LIB_RS, "src/lib.rs#alpha"),
            "",
        ),
    );
    put(
        &fx,
        "docs/boxes/l/l/2026-11-02-moved.md",
        &decision_file(
            "Moved one",
            "open",
            "2026-11-02",
            &anchors_of(LIB_RS, "src/lib.rs#beta"),
            "",
        ),
    );
    put(
        &fx,
        "docs/boxes/l/l/2026-11-03-old.md",
        &decision_file(
            "Old one",
            "superseded",
            "2026-11-03",
            &superseded_on("2026-11-03", "2026-11-10"),
            "",
        ),
    );
    commit_all(&fx);
    fx
}

// ---- the `entry` object of the usage row of a verb that edits an anchored entry ----------------

/// A box that anchors `law` and holds `note` as a kind it does not anchor.
const LAW_BOX: &str = "---\ntitle: L\nlifetime: ledger\nentry_kinds: [law, note]\nanchored_kinds: [law]\nstatuses: {new: open, in-force: deferred, superseded: terminal, dropped: terminal}\ninitial_status: new\n---\nBody.\n";

/// The box `l`, committed, with a git identity: one law anchored on `beta` and one note, both filed
/// through `add` (the door gives them a catalog row). The code under `beta` then changes, so the
/// anchor is stale. Returns the fixture and the keys of the law and of the note.
fn law_repo_with(readme: &str) -> (Fixture, String, String) {
    let fx = repo_fixture();
    // Opted in to the derived index: the box writes below go through `doc`, which refuses a
    // checkout that has not committed the line (E7c-1, R1).
    opt_in(&fx);
    for (k, v) in [
        ("user.name", "t"),
        ("user.email", "t@example.com"),
        ("commit.gpgsign", "false"),
    ] {
        git(&fx.root, &["config", k, v]);
    }
    let hooks = fx.root.join(".git/no-hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    git(
        &fx.root,
        &["config", "core.hooksPath", hooks.to_str().unwrap()],
    );
    put(&fx, "src/lib.rs", LIB_RS);
    put(&fx, "docs/boxes/l/l/readme.md", readme);
    commit_all(&fx);
    let file = |args: &[&str], body: &str| {
        let out = boxed_stdin(&fx, args, body);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
        shown.lines().next().unwrap().to_string()
    };
    let law = file(
        &[
            "l",
            "add",
            "--kind",
            "law",
            "--title",
            "Keep it",
            "--text",
            "body",
            "-",
            "--anchor",
            "src/lib.rs#beta",
        ],
        "Rule text.\n",
    );
    let note = file(
        &[
            "l", "add", "--kind", "note", "--title", "A note", "--text", "body", "-",
        ],
        "Note text.\n",
    );
    commit_all(&fx);
    put(&fx, "src/lib.rs", &LIB_RS.replace("    2\n", "    3\n"));
    (fx, law, note)
}

/// The box `l` of [`LAW_BOX`] with a stale law, as [`law_repo_with`] builds it.
fn law_repo() -> (Fixture, String, String) {
    law_repo_with(LAW_BOX)
}

/// [`LAW_BOX`] that also judges its `law` entries.
const JUDGED_LAW_BOX: &str = "---\ntitle: L\nlifetime: ledger\nentry_kinds: [law, note]\nanchored_kinds: [law]\njudged_kinds: [law]\nstatuses: {new: open, in-force: deferred, superseded: terminal, dropped: terminal}\ninitial_status: new\n---\nBody.\n";

/// The args of an `edit` that replaces `old` by `new` in the entry `entry` of the box `l`.
fn edit_args<'a>(entry: &'a str, old: &'a str, new: &'a str) -> [&'a str; 7] {
    ["l", "edit", entry, "--old", old, "--new", new]
}

#[test]
fn an_edit_of_a_stale_law_records_the_entry_in_its_usage_row() {
    let (fx, law, _) = law_repo();
    with_usage_db(&fx);
    let out = boxed_in(
        &fx,
        Some("sess-law"),
        &edit_args(&law, "Rule text", "Rule changed"),
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        rows[0].input["entry"],
        serde_json::json!({
            "kind": "law",
            "status_from": "new",
            "status_to": "new",
            "anchors_before": "stale",
            "anchors_after": "stale"
        }),
        "{rows:?}"
    );
}

#[test]
fn reaffirm_of_a_stale_law_records_fresh_after() {
    let (fx, law, _) = law_repo();
    // `reaffirm` hashes the anchor at HEAD, so the changed code is committed first.
    commit_all(&fx);
    with_usage_db(&fx);
    let out = boxed_in(&fx, Some("sess-law"), &["l", "reaffirm", &law]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let rows = box_rows(&fx);
    assert_eq!(
        rows[0].input["entry"]["anchors_before"], "stale",
        "{rows:?}"
    );
    assert_eq!(rows[0].input["entry"]["anchors_after"], "fresh", "{rows:?}");
}

// mutation: pass the wikilink brackets on to the key match (the unit test pins `resolve`; this one pins
// that a read verb and a write verb both reach it).
#[test]
fn a_key_written_as_a_wikilink_is_read_by_show_and_by_reaffirm() {
    let (fx, law, _) = law_repo();
    commit_all(&fx);
    let link = format!("[[{law}]]");
    let shown = boxed(&fx, &["l", "show", &link]);
    assert_eq!(shown.status.code(), Some(0), "{}", text(&shown.stdout));
    assert!(
        text(&shown.stdout).contains(&law),
        "{}",
        text(&shown.stdout)
    );
    let out = boxed(&fx, &["l", "reaffirm", &link]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
}

#[test]
fn a_refused_edit_of_a_law_still_writes_a_row_with_equal_statuses() {
    let (fx, law, _) = law_repo();
    with_usage_db(&fx);
    let out = boxed_in(
        &fx,
        Some("sess-law"),
        &edit_args(&law, "text that is not there", "x"),
    );
    assert_ne!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    let entry = &rows[0].input["entry"];
    assert_eq!(entry["status_from"], "new", "{rows:?}");
    assert_eq!(entry["status_to"], "new", "{rows:?}");
}

#[test]
fn a_verb_on_an_unanchored_kind_writes_the_row_without_an_entry_object() {
    let (fx, _, note) = law_repo();
    with_usage_db(&fx);
    let out = boxed_in(
        &fx,
        Some("sess-law"),
        &edit_args(&note, "Note text", "Note changed"),
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].input.get("entry").is_none(), "{rows:?}");
}

#[test]
fn without_a_usage_db_the_run_writes_no_row_and_prints_the_same() {
    let (plain, plain_law, _) = law_repo();
    let (recorded, recorded_law, _) = law_repo();
    with_usage_db(&recorded);
    // The two repositories file their law on the same day, so the keys are equal.
    assert_eq!(plain_law, recorded_law);
    let args = edit_args(&plain_law, "Rule text", "Rule changed");
    let a = boxed_in(&plain, Some("sess-law"), &args);
    let b = boxed_in(&recorded, Some("sess-law"), &args);
    assert!(!plain.root.join(".codescout/usage.db").exists());
    assert_eq!(a.status.code(), b.status.code());
    assert_eq!(text(&a.stdout), text(&b.stdout));
    assert_eq!(box_rows(&recorded).len(), 1);
}

// ---- a box that lists `judged_kinds` judges those kinds by their anchors ------------------------

#[test]
fn a_stale_law_is_judged_when_the_readme_lists_judged_kinds() {
    let (fx, _, _) = law_repo_with(JUDGED_LAW_BOX);
    let out = boxed(&fx, &["l", "decisions"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(
        shown.contains("(law)") && shown.contains("suspect"),
        "{shown}"
    );
    assert!(shown.contains("anchor src/lib.rs#beta changed"), "{shown}");
}

#[test]
fn without_judged_kinds_a_law_is_not_judged() {
    let (fx, _, _) = law_repo();
    let shown = text(&boxed(&fx, &["l", "decisions"]).stdout);
    assert!(shown.contains("0 in force, 0 suspect"), "{shown}");
    let checked = text(&boxed(&fx, &["l", "check"]).stdout);
    assert!(!checked.contains("suspect decisions"), "{checked}");
}

#[test]
fn check_the_open_view_and_the_hot_view_flag_a_stale_law() {
    let (fx, _, _) = law_repo_with(JUDGED_LAW_BOX);
    let checked = text(&boxed(&fx, &["l", "check"]).stdout);
    assert!(checked.contains("suspect decisions (1)"), "{checked}");
    let open = text(&boxed(&fx, &["l"]).stdout);
    assert!(
        open.contains("decisions: 1 in force, 1 suspect (codescout box l decisions)"),
        "{open}"
    );
    assert!(
        open.contains("SUSPECT: anchor src/lib.rs#beta changed"),
        "{open}"
    );
}

// The root view builds the same hot view as `codescout box l`: a suspect entry whose status is
// terminal is hot for being suspect, in the line of the root as in the box.
#[test]
fn the_root_view_counts_a_suspect_terminal_law_as_hot_like_the_box_does() {
    let readme = JUDGED_LAW_BOX.replace("dropped: terminal}", "dropped: terminal, kept: terminal}");
    let (fx, law, _) = law_repo_with(&readme);
    let closed = boxed_stdin(
        &fx,
        &["l", "close", &law, "kept", "--text", "reason", "-"],
        "r\n",
    );
    assert_eq!(closed.status.code(), Some(0), "{}", text(&closed.stdout));
    let open = text(&boxed(&fx, &["l"]).stdout);
    assert!(
        open.contains("SUSPECT: anchor src/lib.rs#beta changed"),
        "{open}"
    );
    let root = text(&boxed(&fx, &[]).stdout);
    let line = root
        .lines()
        .find(|l| l.contains("l (ledger)"))
        .unwrap_or("");
    assert!(
        line.contains("2 hot"),
        "the note and the suspect law: {root}"
    );
}

// A view that could not judge the suspect flags says so: no flag is not "nothing is suspect".
#[test]
fn a_hot_view_whose_flags_could_not_be_judged_says_so() {
    use std::os::unix::fs::PermissionsExt;
    let (fx, _, note) = law_repo_with(JUDGED_LAW_BOX);
    let file = fx.root.join(format!("docs/boxes/l/l/{note}.md"));
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    let hot = text(&boxed(&fx, &["l"]).stdout);
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(hot.contains("suspect flags not judged"), "{hot}");
}

#[test]
fn the_root_decisions_view_and_decisions_at_list_no_law() {
    let (fx, _, _) = law_repo_with(JUDGED_LAW_BOX);
    let root = text(&boxed(&fx, &["decisions"]).stdout);
    assert_eq!(root, "decisions: no box holds a decision\n");
    // This half guards `judge::in_force_at`, which counts decisions only. It would also pass if
    // `decisions()` handed the judged kinds to `box_views` for `--at`: that argument is not the guard.
    let at = text(&boxed(&fx, &["l", "decisions", "--at", "2026-12-31"]).stdout);
    assert!(!at.contains("Keep it"), "{at}");
}

#[test]
fn a_decision_whose_key_is_also_a_plan_file_stem_is_still_judged_suspect() {
    let fx = decisions_repo();
    // A plan whose file stem is the key of the decision `2026-11-02-moved`: the key names two files.
    put(
        &fx,
        "docs/plans/2026-11-02-moved.md",
        "---\ntitle: The plan\n---\nA plan.\n",
    );
    commit_all(&fx);
    put(&fx, "src/lib.rs", &LIB_RS.replace("    2\n", "    3\n"));
    let out = boxed(&fx, &["l", "decisions"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(
        shown.contains("- [[2026-11-02-moved]] open since 2026-11-02, suspect: Moved one\n")
            && shown
                .contains("    anchor src/lib.rs#beta changed (the file has uncommitted edits)\n"),
        "{shown}"
    );
}

#[test]
fn decisions_lists_the_decisions_in_force_with_their_state() {
    let fx = decisions_repo();
    // The code under the second decision changes after the commit: the working tree is what is read.
    put(&fx, "src/lib.rs", &LIB_RS.replace("    2\n", "    3\n"));
    let out = boxed(&fx, &["l", "decisions"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert_eq!(
        shown,
        "decisions: l (docs/boxes/l/l): 2 in force, 1 suspect, 1 hidden (superseded, dropped or promoted)\n\
         - [[2026-11-02-moved]] open since 2026-11-02, suspect: Moved one\n\
         \x20   anchor src/lib.rs#beta changed (the file has uncommitted edits)\n\
         - [[2026-11-01-fresh]] open since 2026-11-01, fresh: Fresh one\n\
         next, for a changed anchor: commit the file, then refresh existing anchors with codescout box <box> reaffirm <entry> --text reason - (stdin says what changed; it is kept, dated, under Reaffirmed)\n"
    );
    // `--json` carries the same facts.
    let out = boxed(&fx, &["l", "decisions", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&text(&out.stdout)).expect("one JSON object");
    let b = &v["boxes"][0];
    assert_eq!(
        (
            b["in_force"].as_u64(),
            b["suspect"].as_u64(),
            b["hidden"].as_u64()
        ),
        (Some(2), Some(1), Some(1)),
        "{v}"
    );
    assert_eq!(b["decisions"][0]["state"], "suspect", "{v}");
    assert_eq!(
        b["decisions"][0]["reasons"][0]["kind"], "anchor_changed",
        "{v}"
    );
    assert_eq!(b["decisions"][1]["state"], "fresh", "{v}");
    // A box with no decision still answers.
    put(&fx, "docs/boxes/e/e/readme.md", DECISION_BOX);
    let out = boxed(&fx, &["e", "decisions"]);
    assert_eq!(
        text(&out.stdout),
        "decisions: e (docs/boxes/e/e): 0 in force, 0 suspect, 0 hidden (superseded, dropped or promoted)\n"
    );
}

#[test]
fn decisions_at_a_date_lists_what_was_in_force_then() {
    let fx = decisions_repo();
    // 2026-11-03 old (created) .. 2026-11-10 (left force); fresh and moved are created earlier.
    let at = |date: &str| text(&boxed(&fx, &["l", "decisions", "--at", date]).stdout);
    let nov5 = at("2026-11-05");
    assert!(
        nov5.starts_with("decisions: l (docs/boxes/l/l) on 2026-11-05: 3 in force\n"),
        "{nov5}"
    );
    assert!(
        nov5.contains("- [[2026-11-03-old]] created 2026-11-03: Old one\n"),
        "{nov5}"
    );
    let nov10 = at("2026-11-10");
    assert!(
        nov10.contains(": 2 in force\n") && !nov10.contains("2026-11-03-old"),
        "left force that day: {nov10}"
    );
    let nov1 = at("2026-11-01");
    assert!(
        nov1.contains(": 1 in force\n") && nov1.contains("[[2026-11-01-fresh]]"),
        "{nov1}"
    );
    assert!(
        !nov5.contains("fresh,") && !nov5.contains("suspect"),
        "no state in the past: {nov5}"
    );
    // The date is a flag of the verb at the root too, and `--json` may follow it.
    let out = boxed(&fx, &["decisions", "--at", "2026-11-05", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&text(&out.stdout)).expect("one JSON object");
    assert_eq!(v["at"], "2026-11-05", "{v}");
    assert_eq!(v["boxes"][0]["in_force"], 3, "{v}");
}

/// Two boxes: `a` holds a decision superseded on 2026-11-10 by one of `b`, and `b` another.
fn chain_repo() -> Fixture {
    let fx = repo_fixture();
    put(&fx, "docs/boxes/a/a/readme.md", DECISION_BOX);
    put(&fx, "docs/boxes/b/b/readme.md", DECISION_BOX);
    put(
        &fx,
        "docs/boxes/a/a/2026-11-01-old.md",
        &decision_file(
            "Old",
            "superseded",
            "2026-11-01",
            &superseded_on("2026-11-01", "2026-11-10"),
            "**Superseded by:** [[2026-11-10-new]]",
        ),
    );
    put(
        &fx,
        "docs/boxes/b/b/2026-11-10-new.md",
        &decision_file(
            "New",
            "open",
            "2026-11-10",
            "",
            "**Supersedes:** [[2026-11-01-old]]",
        ),
    );
    put(
        &fx,
        "docs/boxes/b/b/2026-11-02-other.md",
        &decision_file("Other", "open", "2026-11-02", "", ""),
    );
    commit_all(&fx);
    fx
}

#[test]
fn timeline_entry_follows_a_chain_across_two_boxes() {
    let fx = chain_repo();
    let out = boxed(&fx, &["a", "timeline", "--entry", "old"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert_eq!(
        shown,
        "timeline: chain [[2026-11-01-old]] -> [[2026-11-10-new]]: 4 items\n\
         2026-11-01 [[2026-11-01-old]] (a) created open\n\
         2026-11-10 [[2026-11-01-old]] (a) open -> superseded\n\
         2026-11-10 [[2026-11-01-old]] (a) superseded by [[2026-11-10-new]] (b)\n\
         2026-11-10 [[2026-11-10-new]] (b) created open\n",
        "the unrelated decision of b is not on the chain"
    );
    // The same chain from the other end, and a date that cuts the history.
    let out = boxed(
        &fx,
        &[
            "b",
            "timeline",
            "--entry",
            "2026-11-10-new",
            "--since",
            "2026-11-10",
        ],
    );
    let shown = text(&out.stdout);
    assert!(
        shown.starts_with(
            "timeline: chain [[2026-11-01-old]] -> [[2026-11-10-new]] since 2026-11-10: 3 items\n"
        ),
        "{shown}"
    );
    assert!(
        !shown.contains("created open\n2026-11-10 [[2026-11-01-old]]"),
        "{shown}"
    );
    // The box's own timeline lists its decisions only, oldest first.
    let out = boxed(&fx, &["b", "timeline"]);
    let shown = text(&out.stdout);
    assert_eq!(
        shown,
        "timeline: b (docs/boxes/b/b): 2 items\n\
         2026-11-02 [[2026-11-02-other]] (b) created open\n\
         2026-11-10 [[2026-11-10-new]] (b) created open\n"
    );
    // A fragment that fits no decision of the box is refused, not guessed.
    let out = boxed(&fx, &["b", "timeline", "--entry", "zzz"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        text(&out.stdout).starts_with("NOT SHOWN — no decision matches \"zzz\""),
        "{}",
        text(&out.stdout)
    );
}

// mutation: filter a box's timeline by the collection key, which a collection of another box can share.
#[test]
fn a_box_timeline_holds_its_own_folder_only_when_another_box_has_a_collection_of_its_name() {
    let fx = repo_fixture();
    put(&fx, "docs/boxes/a/s/readme.md", DECISION_BOX);
    put(&fx, "docs/boxes/b/s/readme.md", DECISION_BOX);
    put(
        &fx,
        "docs/boxes/a/s/2026-11-01-aye.md",
        &decision_file(
            "Aye",
            "open",
            "2026-11-01",
            "",
            "**Rests on:** [[2026-11-02-bee]]",
        ),
    );
    put(
        &fx,
        "docs/boxes/b/s/2026-11-02-bee.md",
        &decision_file("Bee", "open", "2026-11-02", "", ""),
    );
    commit_all(&fx);
    // `bee` is loaded for `aye`'s citation, and its collection is also called `s`.
    let out = boxed(&fx, &["a/s", "timeline"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert_eq!(
        shown,
        "timeline: s (docs/boxes/a/s): 1 item\n\
         2026-11-01 [[2026-11-01-aye]] (s) created open\n"
    );
}

/// Three decisions in a chain over two boxes (`a` -> `b` -> `a`), and a plan file under
/// `docs/superpowers/plans/` that shares the stem of each of them.
fn plan_stem_chain_repo() -> Fixture {
    let fx = repo_fixture();
    put(&fx, "docs/boxes/a/a/readme.md", DECISION_BOX);
    put(&fx, "docs/boxes/b/b/readme.md", DECISION_BOX);
    put(
        &fx,
        "docs/boxes/a/a/2026-11-01-old.md",
        &decision_file(
            "Old",
            "superseded",
            "2026-11-01",
            &superseded_on("2026-11-01", "2026-11-05"),
            "**Superseded by:** [[2026-11-05-mid]]",
        ),
    );
    put(
        &fx,
        "docs/boxes/b/b/2026-11-05-mid.md",
        &decision_file(
            "Mid",
            "superseded",
            "2026-11-05",
            &superseded_on("2026-11-05", "2026-11-09"),
            "**Supersedes:** [[2026-11-01-old]]\n\n**Superseded by:** [[2026-11-09-new]]",
        ),
    );
    put(
        &fx,
        "docs/boxes/a/a/2026-11-09-new.md",
        &decision_file(
            "New",
            "open",
            "2026-11-09",
            "",
            "**Supersedes:** [[2026-11-05-mid]]",
        ),
    );
    for stem in ["2026-11-01-old", "2026-11-05-mid", "2026-11-09-new"] {
        put(
            &fx,
            &format!("docs/superpowers/plans/{stem}.md"),
            "# the plan\n\nWhat the decision carries out.\n",
        );
    }
    commit_all(&fx);
    fx
}

#[test]
fn timeline_entry_follows_a_chain_whose_keys_are_also_plan_file_stems() {
    let fx = plan_stem_chain_repo();
    let chain = "[[2026-11-01-old]] -> [[2026-11-05-mid]] -> [[2026-11-09-new]]";
    for (boxname, entry) in [
        ("a", "2026-11-01-old"),
        ("b", "2026-11-05-mid"),
        ("a", "2026-11-09-new"),
    ] {
        let out = boxed(&fx, &[boxname, "timeline", "--entry", entry]);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
        assert!(
            shown.starts_with(&format!("timeline: chain {chain}: 7 items\n")),
            "from {entry}: {shown}"
        );
        // The row of a supersession names the box of its successor, though a plan shares the key.
        assert!(
            shown.contains("(a) superseded by [[2026-11-05-mid]] (b)\n"),
            "from {entry}: {shown}"
        );
        assert!(
            shown.contains("(b) superseded by [[2026-11-09-new]] (a)\n"),
            "from {entry}: {shown}"
        );
        let out = boxed(&fx, &[boxname, "timeline", "--entry", entry, "--json"]);
        let v: serde_json::Value =
            serde_json::from_str(&text(&out.stdout)).expect("one JSON object");
        let items = v["items"].as_array().expect("items");
        assert_eq!(items.len(), 7, "from {entry}: {v}");
        let by_box: Vec<(&str, &str)> = items
            .iter()
            .filter(|i| i["kind"] == "superseded_by")
            .map(|i| {
                (
                    i["by"].as_str().unwrap(),
                    i["by_box"].as_str().unwrap_or("-"),
                )
            })
            .collect();
        assert_eq!(
            by_box,
            vec![("2026-11-05-mid", "b"), ("2026-11-09-new", "a")],
            "from {entry}: {v}"
        );
    }
}
/// Two boxes, `a` and `b`, that each hold a decision named `2026-11-01-twin`, and one decision of
/// `a` that no chain reaches.
fn twin_key_repo() -> Fixture {
    let fx = repo_fixture();
    put(&fx, "docs/boxes/a/a/readme.md", DECISION_BOX);
    put(&fx, "docs/boxes/b/b/readme.md", DECISION_BOX);
    put(
        &fx,
        "docs/boxes/a/a/2026-11-01-twin.md",
        &decision_file("Twin of a", "open", "2026-11-01", "", ""),
    );
    put(
        &fx,
        "docs/boxes/b/b/2026-11-01-twin.md",
        &decision_file("Twin of b", "open", "2026-11-03", "", ""),
    );
    commit_all(&fx);
    fx
}

#[test]
fn timeline_entry_refuses_a_key_that_two_decisions_of_the_repository_share() {
    let fx = twin_key_repo();
    // Scoped to one box, the entry is held once there, but the repository holds it twice.
    let out = boxed(&fx, &["a", "timeline", "--entry", "2026-11-01-twin"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}{}", text(&out.stderr));
    assert!(shown.starts_with("NOT SHOWN — "), "{shown}");
    for named in [
        "docs/boxes/a/a/2026-11-01-twin.md (box a)",
        "docs/boxes/b/b/2026-11-01-twin.md (box b)",
    ] {
        assert!(shown.contains(named), "{named}: {shown}");
    }
    let out = boxed(
        &fx,
        &["a", "timeline", "--entry", "2026-11-01-twin", "--json"],
    );
    assert_eq!(out.status.code(), Some(2));
    let v: serde_json::Value = serde_json::from_str(&text(&out.stdout)).expect("one JSON object");
    assert_eq!(v["shown"], false, "{v}");
    assert!(
        v["not_shown"]
            .as_str()
            .is_some_and(|r| r.contains("docs/boxes/b/b/2026-11-01-twin.md (box b)")),
        "{v}"
    );
    // Across every box, the two held decisions tie, and each candidate names its box and file.
    let out = boxed(&fx, &["timeline", "--entry", "2026-11-01-twin"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    for named in [
        "docs/boxes/a/a/2026-11-01-twin.md (box a)",
        "docs/boxes/b/b/2026-11-01-twin.md (box b)",
    ] {
        assert!(shown.contains(named), "{named}: {shown}");
    }
}

#[test]
fn the_root_decisions_and_timeline_cover_every_box_and_an_ended_stream() {
    let fx = repo_fixture();
    put(&fx, "docs/boxes/a/a/readme.md", DECISION_BOX);
    put(
        &fx,
        "docs/boxes/a/a/2026-11-01-live.md",
        &decision_file("Live one", "open", "2026-11-01", "", ""),
    );
    // An ended stream stays where it is, with `ended:` in its readme.
    put(
        &fx,
        "docs/boxes/z/z/readme.md",
        &DECISION_BOX.replace(
            "lifetime: ledger\n",
            "lifetime: stream\nexit_when: it ships\nended: 2026-11-03\n",
        ),
    );
    put(
        &fx,
        "docs/boxes/z/z/2026-11-02-kept.md",
        &decision_file("Kept one", "done", "2026-11-02", "", ""),
    );
    commit_all(&fx);
    let out = boxed(&fx, &["decisions"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(
        shown.contains("decisions: a (docs/boxes/a/a): 1 in force, 0 suspect, 0 hidden")
            && shown
                .contains("- [[2026-11-01-live]] open since 2026-11-01, unanchored: Live one\n"),
        "{shown}"
    );
    assert!(
        shown.contains("decisions: z (docs/boxes/z/z): 1 in force")
            && shown
                .contains("- [[2026-11-02-kept]] done since 2026-11-02, unanchored: Kept one\n"),
        "a decision in force in an ended stream stays in force: {shown}"
    );
    let out = boxed(&fx, &["timeline"]);
    let shown = text(&out.stdout);
    assert_eq!(
        shown,
        "timeline: every box: 2 items\n\
         2026-11-01 [[2026-11-01-live]] (a) created open\n\
         2026-11-02 [[2026-11-02-kept]] (z) created done\n"
    );
    // The root views answer to their own names: `decisions` is no box key.
    assert!(!shown.contains("NOT SHOWN"), "{shown}");
}

// mutation: refuse `close` for an entry of a stream that has ended (the command that `check` names
// for a hand-written `**Supersedes:**` line on a live target).
#[test]
fn close_superseded_works_for_a_decision_of_an_ended_stream_where_check_names_it() {
    let fx = repo_fixture();
    opt_in(&fx);
    let stream = DECISION_BOX.replace(
        "lifetime: ledger\n",
        "lifetime: stream\nexit_when: it ships\n",
    );
    put(&fx, "docs/boxes/z/z/readme.md", &stream);
    put(&fx, "docs/boxes/a/a/readme.md", DECISION_BOX);
    commit_all(&fx);
    let added = boxed(
        &fx,
        &[
            "z",
            "add",
            r#"{"title":"Kept one","kind":"decision","body":"We keep it."}"#,
        ],
    );
    assert_eq!(added.status.code(), Some(0), "{}", text(&added.stdout));
    let key = text(&added.stdout)
        .lines()
        .next()
        .unwrap()
        .trim()
        .to_string();
    // The stream ends where it stands, and a decision of another box replaces the kept one by hand.
    put(
        &fx,
        "docs/boxes/z/z/readme.md",
        &stream.replace(
            "exit_when: it ships\n",
            "exit_when: it ships\nended: 2026-11-03\n",
        ),
    );
    put(
        &fx,
        "docs/boxes/a/a/2026-11-05-new.md",
        &decision_file(
            "New one",
            "open",
            "2026-11-05",
            "",
            &format!("**Supersedes:** [[{key}]]"),
        ),
    );
    commit_all(&fx);
    let check = boxed(&fx, &["a", "check"]);
    assert!(
        text(&check.stdout).contains(&format!("run `codescout box z close {key} superseded`")),
        "{}",
        text(&check.stdout)
    );
    let close = boxed(&fx, &["z", "close", &key, "superseded"]);
    assert_eq!(
        close.status.code(),
        Some(0),
        "{}{}",
        text(&close.stdout),
        text(&close.stderr)
    );
    let after = std::fs::read_to_string(fx.root.join(format!("docs/boxes/z/z/{key}.md"))).unwrap();
    assert!(after.contains("\nstatus: superseded\n"), "{after}");
    // The close writes no `**Superseded by:**` line, and the chain still reaches the replacement.
    let tl = text(&boxed(&fx, &["timeline", "--entry", &key]).stdout);
    assert!(tl.contains("2026-11-05-new"), "{tl}");
}

/// Every file under `dir` but the repository's own `.git`, by path, with its bytes.
fn snapshot(dir: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn walk(
        base: &std::path::Path,
        dir: &std::path::Path,
        out: &mut std::collections::BTreeMap<String, Vec<u8>>,
    ) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.file_name().is_some_and(|n| n == ".git") {
                continue;
            }
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                let rel = path
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                out.insert(rel, std::fs::read(&path).unwrap());
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

#[test]
fn a_read_changes_no_file_and_two_runs_give_the_same_json() {
    let fx = chain_repo();
    put(&fx, "src/lib.rs", LIB_RS);
    put(
        &fx,
        "docs/boxes/b/b/2026-11-03-anchored.md",
        &decision_file(
            "Anchored",
            "open",
            "2026-11-03",
            &anchors_of(LIB_RS, "src/lib.rs#alpha"),
            "**Rests on:** [[2026-11-01-old]]",
        ),
    );
    commit_all(&fx);
    let before = snapshot(&fx.root);
    let status_before = git(&fx.root, &["status", "--porcelain"]);
    let runs: [&[&str]; 8] = [
        &["b", "decisions", "--json"],
        &["b", "timeline", "--json"],
        &["decisions", "--json"],
        &["timeline", "--json"],
        &["decisions", "--at", "2026-11-05", "--json"],
        &["a", "timeline", "--entry", "old", "--json"],
        &["b", "decisions"],
        &["timeline"],
    ];
    for args in runs {
        let first = boxed(&fx, args);
        let second = boxed(&fx, args);
        assert_eq!(
            first.status.code(),
            Some(0),
            "{args:?}: {}",
            text(&first.stdout)
        );
        assert_eq!(
            first.stdout, second.stdout,
            "{args:?}: the same bytes twice"
        );
        let shown = text(&first.stdout);
        assert!(
            !shown.contains(fx.root.to_str().unwrap()),
            "{args:?}: no absolute path in the output: {shown}"
        );
        if args.contains(&"--json") {
            serde_json::from_str::<serde_json::Value>(&shown).expect("one JSON object");
        }
    }
    assert_eq!(snapshot(&fx.root), before, "a read changes no file");
    assert_eq!(git(&fx.root, &["status", "--porcelain"]), status_before);
}

#[test]
fn a_box_named_decisions_or_timeline_is_refused_by_box_new() {
    let fx = repo_fixture();
    for key in ["decisions", "timeline"] {
        let out = boxed(
            &fx,
            &["new", "worklog", &format!("{key}/{key}"), "--title", "T"],
        );
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{key}: {shown}");
        assert!(
            shown.starts_with(&format!(
                "NOT DONE — the box name \"{key}\" is reserved (at, batched, changes, decisions, flush, graph, help, merge-entry, migrate, mv, new, relayout, scratch, scripts, target, timeline)"
            )),
            "{shown}"
        );
    }
    assert!(!fx.root.join("docs/boxes").exists(), "nothing was written");
}

#[test]
fn the_open_view_counts_decisions_only_in_a_box_that_holds_one() {
    let fx = decisions_repo();
    // A box that declares no decision kind, and one that declares it and holds none.
    put(&fx, "docs/boxes/p/p/readme.md", LEDGER);
    put(&fx, "docs/boxes/q/q/readme.md", DECISION_BOX);
    commit_all(&fx);
    put(&fx, "src/lib.rs", &LIB_RS.replace("    2\n", "    3\n"));
    let out = boxed(&fx, &["l"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(
        shown.contains("\ndecisions: 2 in force, 1 suspect (codescout box l decisions)\n"),
        "{shown}"
    );
    for key in ["p", "q"] {
        let shown = text(&boxed(&fx, &[key]).stdout);
        assert!(!shown.contains("decisions:"), "{key}: {shown}");
    }
    let v: serde_json::Value =
        serde_json::from_str(&text(&boxed(&fx, &["l", "--json"]).stdout)).unwrap();
    assert_eq!(
        v["decisions"],
        serde_json::json!({"in_force": 2, "suspect": 1}),
        "{v}"
    );
    let v: serde_json::Value =
        serde_json::from_str(&text(&boxed(&fx, &["p", "--json"]).stdout)).unwrap();
    assert!(v.get("decisions").is_none(), "{v}");
}

#[test]
fn decisions_and_timeline_refuse_a_bad_date_with_not_shown_and_exit_2() {
    let fx = decisions_repo();
    for args in [
        &["l", "decisions", "--at", "2026-13-01"][..],
        &["l", "decisions", "--at", "yesterday"],
        &["l", "decisions", "--at", "2026-11-5"],
        &["l", "timeline", "--since", "11/05/2026"],
        &["l", "timeline", "--since", "2026-11-05T10:00"],
        &["decisions", "--at", "nope"],
        &["timeline", "--since", "nope"],
    ] {
        let out = boxed(&fx, args);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {shown}");
        assert!(shown.starts_with("NOT SHOWN — "), "{args:?}: {shown}");
        assert_eq!(shown.lines().count(), 1, "{args:?}: {shown}");
        assert!(
            shown.contains("usage: codescout box [<key>] "),
            "{args:?}: {shown}"
        );
    }
    let out = boxed(&fx, &["l", "decisions", "--at", "nope", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&text(&out.stdout)).expect("one JSON object");
    assert!(
        v["not_shown"].as_str().unwrap().contains("YYYY-MM-DD"),
        "{v}"
    );
    // A flag with no value is not a date to refuse: it is ignored, and the note says so.
    let out = boxed(&fx, &["l", "decisions", "--at"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(
        shown.contains("note: `--at` had no value; ignored"),
        "{shown}"
    );
}

#[test]
fn decisions_and_timeline_leave_a_call_box_row_like_the_other_core_reads() {
    let fx = decisions_repo();
    with_usage_db(&fx);
    for args in [
        &["l", "decisions", "--at", "2026-11-05", "--json"][..],
        &["l", "timeline"],
        &["decisions"],
        &["timeline", "--since", "2026-11-01", "--json"],
        &["l", "decisions", "--at", "nope"],
        &["decisions", "--help"],
        &["l", "timeline", "--help"],
    ] {
        boxed_in(&fx, Some("sess-tl"), args);
    }
    let rows = box_rows(&fx);
    let seen: Vec<(String, String, String, serde_json::Value)> = rows
        .iter()
        .map(|r| {
            (
                r.input["key"].to_string(),
                r.input["verb"].as_str().unwrap().to_string(),
                r.outcome.clone(),
                r.input["args"].clone(),
            )
        })
        .collect();
    let want = |key: &str, verb: &str, outcome: &str, args: serde_json::Value| {
        (key.to_string(), verb.to_string(), outcome.to_string(), args)
    };
    assert_eq!(
        seen,
        vec![
            want(
                "\"l\"",
                "decisions",
                "success",
                serde_json::json!(["--at", "2026-11-05"])
            ),
            want("\"l\"", "timeline", "success", serde_json::json!([])),
            want("null", "decisions", "success", serde_json::json!([])),
            want(
                "null",
                "timeline",
                "success",
                serde_json::json!(["--since", "2026-11-01"])
            ),
            want(
                "\"l\"",
                "decisions",
                "error",
                serde_json::json!(["--at", "nope"])
            ),
            want("null", "help", "success", serde_json::json!(["decisions"])),
            want("\"l\"", "help", "success", serde_json::json!(["timeline"])),
        ],
        "{rows:?}"
    );
    assert!(
        rows[4]
            .error_msg
            .as_deref()
            .is_some_and(|m| m.contains("YYYY-MM-DD")),
        "{:?}",
        rows[4]
    );
    assert!(rows
        .iter()
        .all(|r| r.cc_session_id.as_deref() == Some("sess-tl")));
}

#[test]
fn the_help_of_decisions_and_timeline_is_their_usage_at_the_root_and_in_a_box() {
    let fx = decisions_repo();
    for (args, usage) in [
        (
            &["decisions", "--help"][..],
            "codescout box [<key>] decisions [--at YYYY-MM-DD] [--judged] [--json]",
        ),
        (
            &["l", "decisions", "--help"],
            "codescout box [<key>] decisions [--at YYYY-MM-DD] [--judged] [--json]",
        ),
        (&["help", "decisions"], "codescout box [<key>] decisions"),
        (
            &["timeline", "-h"],
            "codescout box [<key>] timeline [--since YYYY-MM-DD] [--entry <entry>] [--json]",
        ),
        (&["l", "help", "timeline"], "codescout box [<key>] timeline"),
    ] {
        let out = boxed(&fx, args);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {shown}");
        assert!(shown.starts_with(usage), "{args:?}: {shown}");
    }
    // The text names the history of a log-less entry.
    let shown = text(&boxed(&fx, &["help", "timeline"]).stdout);
    assert!(
        shown.contains("an entry whose log has no creation item shows one `created <status>` line"),
        "{shown}"
    );
}

// ---- the core `add` ------------------------------------------------------------------------------

const RESIDUALS: &str = "---\ntitle: Residuals\ncommit: new-entries\nlifetime: ledger\nentry_kinds: [residual, finding]\nfields:\n  direction:\n    type: enum\n    values: [collections, box, code-mode]\nstatuses: {new: open, open: open, blocked: blocked, done: terminal}\ninitial_status: new\n---\nBody.\n";

/// The box `residuals` (a ledger with `commit: new-entries`, two kinds and the `direction` field)
/// in a real git repository with everything committed, a local identity and a hooks folder of its
/// own, so no machine configuration is read.
fn residuals_box(fx: &Fixture) {
    identity_repo(fx);
    let dir = fx.root.join("docs/boxes/residuals/residuals");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("readme.md"), RESIDUALS).unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "first"]);
}

/// Replace the fixture's empty `.git` folder by a real repository with a local identity and a
/// hooks folder of its own, so a commit works on any machine and reads no machine configuration.
fn identity_repo(fx: &Fixture) {
    std::fs::remove_dir_all(fx.root.join(".git")).unwrap();
    git(&fx.root, &["init", "-q", "-b", "trunk"]);
    git(&fx.root, &["config", "user.name", "t"]);
    git(&fx.root, &["config", "user.email", "t@example.com"]);
    git(&fx.root, &["config", "commit.gpgsign", "false"]);
    let hooks = fx.root.join(".git/no-hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    git(
        &fx.root,
        &["config", "core.hooksPath", hooks.to_str().unwrap()],
    );
}

/// A body file outside the project, for `--text body <file>` in a run whose stdin is closed.
fn body_file(fx: &Fixture, text: &str) -> String {
    let path = fx.state.path().join("body.md");
    std::fs::write(&path, text).unwrap();
    path.to_str().unwrap().to_string()
}

#[test]
fn core_add_over_the_cap_files_the_children_and_commits_them_with_the_index() {
    let fx = fixture();
    opt_in(&fx);
    identity_repo(&fx);
    let dir = fx.root.join("docs/boxes/capped/capped");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("readme.md"),
        "---\ntitle: Capped\ncommit: new-entries\nentry_cap: 200\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nBody.\n",
    )
    .unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "first"]);
    let mut body = String::from("Intro.\n");
    for i in 1..=3 {
        body.push_str(&format!("\n## Part {i}\n\n{}\n", "x".repeat(120)));
    }

    let out = boxed_stdin(
        &fx,
        &["capped", "add", "--title", "Big", "--text", "body", "-"],
        &body,
    );

    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    let lines: Vec<&str> = shown.lines().collect();
    assert!(lines[0].ends_with("-big"), "the index key first: {shown}");
    // The size of the index entry against the cap follows the key: the text of its body, as the cap
    // counts it and `edit` measures it.
    let index = std::fs::read_to_string(dir.join(format!("{}.md", lines[0]))).unwrap();
    let index_text = index.splitn(3, "---\n").nth(2).unwrap().trim().len();
    assert_eq!(lines[1], format!("bytes: {index_text} of 200"), "{shown}");
    assert!(
        lines[2].starts_with("split: 3 sections over the cap of 200 B became child entries: "),
        "{shown}"
    );
    let committed = git(&fx.root, &["show", "--name-only", "--format=", "HEAD"]);
    assert_eq!(
        committed
            .lines()
            .filter(|l| l.starts_with("docs/boxes/capped/capped/2"))
            .count(),
        4,
        "the index and its three children, in one commit: {committed}"
    );
}

#[test]
fn core_add_files_an_entry_in_residuals_and_commits_it() {
    let fx = fixture();
    opt_in(&fx);
    residuals_box(&fx);
    let head = git(&fx.root, &["rev-parse", "HEAD"]);
    // The JSON that `residuals add` takes, on stdin, as `codescout box residuals add < entry.json`;
    // its status is not the readme's initial one, so the entry shows that it went through.
    let payload = r#"{"entry_kind":"residual","title":"The core add files this","body":"b\n","status":"open","fields":{"direction":"box"}}"#;
    let out = boxed_stdin(&fx, &["residuals", "add"], payload);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert_eq!(stdout.lines().count(), 1, "the key alone: {stdout}");
    let key = stdout.trim_end();
    assert!(key.ends_with("-the-core-add-files-this"), "{stdout}");
    assert!(
        text(&out.stderr)
            .lines()
            .any(|l| l.starts_with("committed ") && l.ends_with(": 1 new file(s)")),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(
        git(&fx.root, &["rev-parse", "HEAD~1"]),
        head,
        "one commit on top"
    );
    let rel = format!("docs/boxes/residuals/residuals/{key}.md");
    assert_eq!(
        git(&fx.root, &["show", "--name-only", "--format=", "HEAD"]),
        rel,
        "the commit holds the new entry alone"
    );
    assert_eq!(
        git(&fx.root, &["log", "-1", "--format=%s"]),
        "docs(trackers): residuals: add filed 1 entry"
    );
    let entry = std::fs::read_to_string(fx.root.join(&rel)).unwrap();
    assert!(entry.contains("\nstatus: open\n"), "{entry}");
    assert!(entry.contains("direction: box"), "{entry}");
    assert!(entry.contains("b\n"), "{entry}");
    assert_eq!(git(&fx.root, &["status", "--porcelain", "--", "docs"]), "");
}

#[test]
fn a_core_write_is_recorded_as_a_call_box_row_with_its_verb() {
    let fx = fixture();
    opt_in(&fx);
    residuals_box(&fx);
    with_usage_db(&fx);
    let body = body_file(&fx, "b\n");
    let args = [
        "residuals",
        "add",
        "--title",
        "Rowed",
        "--kind",
        "residual",
        "--text",
        "body",
        &body,
    ];
    let out = boxed(&fx, &args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    // The same title again: refused, and the row keeps the reason.
    let out = boxed(&fx, &[&args[..], &["--json"][..]].concat());
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stdout));
    let v: serde_json::Value = serde_json::from_str(&text(&out.stdout)).expect("one JSON object");
    let reason = v["not_done"].as_str().unwrap().to_string();
    assert!(
        reason.starts_with("a live entry already has this title: "),
        "{reason}"
    );
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 2, "one row per run: {rows:?}");
    let input = serde_json::json!({
        "key": "residuals",
        "verb": "add",
        "args": ["--title", "Rowed", "--kind", "residual", "--text", "body", body],
    });
    // The write is attributed: one repo-relative path, the new entry (its key holds today's date).
    let (call, written) = call_and_written_paths(&rows[0]);
    assert_eq!(call, input, "{:?}", rows[0]);
    assert_eq!(written.len(), 1, "{:?}", rows[0]);
    assert!(
        written[0].starts_with("docs/boxes/residuals/residuals/")
            && written[0].ends_with("-rowed.md"),
        "{:?}",
        rows[0]
    );
    assert_eq!(rows[0].outcome, "success", "{:?}", rows[0]);
    assert_eq!(
        rows[1].input, input,
        "`--json` is not recorded: {:?}",
        rows[1]
    );
    assert_eq!(rows[1].outcome, "error", "{:?}", rows[1]);
    assert_eq!(
        rows[1].error_msg.as_deref(),
        Some(format!("exit code 2: {reason}").as_str()),
        "{:?}",
        rows[1]
    );
}

#[test]
fn core_add_names_the_closed_entry_that_holds_the_key_of_the_new_one() {
    let fx = fixture();
    opt_in(&fx);
    residuals_box(&fx);
    let body = body_file(&fx, "b\n");
    let args = [
        "residuals",
        "add",
        "--title",
        "Cache policy",
        "--kind",
        "residual",
        "--text",
        "body",
        &body,
    ];
    let out = boxed(&fx, &args);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let key = text(&out.stdout).trim_end().to_string();
    // Close it by hand: a terminal entry does not block its title, but it holds the key.
    let path = fx
        .root
        .join(format!("docs/boxes/residuals/residuals/{key}.md"));
    let entry = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, entry.replace("\nstatus: new\n", "\nstatus: done\n")).unwrap();
    let out = boxed(&fx, &args);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(
        stdout.starts_with("NOT DONE — box `residuals` has a closed entry at "),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!("/{key}.md (`Cache policy`, status `done`)")),
        "{stdout}"
    );
    assert_eq!(
        std::fs::read_dir(path.parent().unwrap()).unwrap().count(),
        2,
        "the readme and the closed entry: nothing was written"
    );
}

#[test]
fn a_kind_less_add_takes_the_default_kind_of_the_readme_and_says_so() {
    let fx = fixture();
    opt_in(&fx);
    residuals_box(&fx);
    let dir = fx.root.join("docs/boxes/residuals/residuals");
    std::fs::write(
        dir.join("readme.md"),
        RESIDUALS.replace(
            "entry_kinds: [residual, finding]\n",
            "entry_kinds: [residual, finding]\ndefault_kind: finding\n",
        ),
    )
    .unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "default kind"]);
    let out = boxed_stdin(&fx, &["residuals", "add"], r#"{"title":"T","body":"b"}"#);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(
        stdout.contains("\nnote: no kind was given; filed as `finding`, the `default_kind` of box `residuals`; `--kind` names another\n"),
        "{stdout}"
    );
    let filed: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.file_name().unwrap() != "readme.md")
        .collect();
    assert_eq!(filed.len(), 1, "{filed:?}");
    let entry = std::fs::read_to_string(&filed[0]).unwrap();
    assert!(entry.contains("entry_kind: finding\n"), "{entry}");
}

#[test]
fn core_add_refuses_what_the_box_does_not_declare_and_writes_nothing() {
    let fx = fixture();
    opt_in(&fx);
    residuals_box(&fx);
    let dir = fx.root.join("docs/boxes/residuals/residuals");
    let head = git(&fx.root, &["rev-parse", "HEAD"]);
    // Each input breaks one rule that the real `doc` or the grammar of `add` holds; the answer is
    // one `NOT DONE` line that names what the box declares.
    for (input, wants) in [
        (
            r#"{"entry_kind":"bogus","title":"T","body":"b"}"#,
            "NOT DONE — the entry cannot be created: entry_kind \"bogus\" is not declared in the collection readme",
        ),
        (
            r#"{"entry_kind":"residual","title":"T","body":"b","fields":{"nope":"1"}}"#,
            "NOT DONE — the entry cannot be created: field \"nope\" is not a writable field of this collection",
        ),
        (
            r#"{"entry_kind":"residual","title":"T","body":"b","status":"zzz"}"#,
            "NOT DONE — the entry cannot be created: status \"zzz\" is not declared in the collection readme",
        ),
        (
            r#"{"entry_kind":"residual","title":"T","body":"b","source":"docs/x.md"}"#,
            "NOT DONE — `source` is not a key of an entry; the keys are: entry_kind (or kind), title, body, status, fields, tags, distinct_from",
        ),
        (
            r#"{"title":"T","body":"b"}"#,
            "NOT DONE — no entry kind was given, and box `residuals` declares 2 entry kinds: residual, finding",
        ),
    ] {
        let out = boxed_stdin(&fx, &["residuals", "add"], input);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{input}: {stdout}");
        assert!(stdout.starts_with(wants), "{input}: {stdout}");
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            1,
            "{input}: only the readme"
        );
    }
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head, "no commit");
}

#[test]
fn core_add_files_a_title_that_only_the_readme_of_the_box_has() {
    let fx = fixture();
    opt_in(&fx);
    residuals_box(&fx);
    // The readme of `residuals` is titled `Residuals`: it is the schema, not an entry.
    let out = boxed_stdin(
        &fx,
        &["residuals", "add"],
        r#"{"entry_kind":"residual","title":"Residuals","body":"b\n"}"#,
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert!(stdout.trim_end().ends_with("-residuals"), "{stdout}");
    assert!(fx
        .root
        .join(format!(
            "docs/boxes/residuals/residuals/{}.md",
            stdout.trim_end()
        ))
        .exists());
}

#[test]
fn core_add_writes_tags_in_the_new_entry() {
    let fx = fixture();
    opt_in(&fx);
    residuals_box(&fx);
    let out = boxed_stdin(
        &fx,
        &["residuals", "add"],
        r#"{"entry_kind":"residual","title":"Tagged entry","body":"Body","tags":["system","cluster/alpha"]}"#,
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let out = boxed(
        &fx,
        &["residuals", "list", "--tag", "cluster/alpha", "--json"],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let result: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let entries = result["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{stdout}");
    assert_eq!(entries[0]["title"], "Tagged entry", "{stdout}");
    assert_eq!(
        entries[0]["tags"],
        serde_json::json!(["system", "cluster/alpha"]),
        "{stdout}"
    );
}

// ---- the core `now` and `edit` -------------------------------------------------------------------

/// The key of a new entry of `residuals` whose body is `body`, filed by `add` (which commits it).
fn residual_with_body(fx: &Fixture, title: &str, body: &str) -> String {
    let file = body_file(fx, body);
    let out = boxed(
        fx,
        &[
            "residuals",
            "add",
            "--title",
            title,
            "--kind",
            "residual",
            "--text",
            "body",
            &file,
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    text(&out.stdout).trim_end().to_string()
}

fn entry_rel(key: &str) -> String {
    format!("docs/boxes/residuals/residuals/{key}.md")
}

const SECTIONS: &str = "## Goal\n\nkeep me\n\n## Now\n\nold state\n";

/// Run the printed commit line (a shell line) in the fixture project.
fn run_printed_commit(fx: &Fixture, line: &str) -> std::process::Output {
    Command::new("sh")
        .args(["-c", line])
        .current_dir(&fx.root)
        .output()
        .unwrap()
}

// mutation: make `now` or `edit` commit the entry itself (HEAD moves), or print no line.
#[test]
fn core_now_and_edit_change_the_entry_and_print_a_commit_line_that_commits_it() {
    let fx = fixture();
    opt_in(&fx);
    residuals_box(&fx);
    let key = residual_with_body(&fx, "Cache policy", SECTIONS);
    let rel = entry_rel(&key);
    let head = git(&fx.root, &["rev-parse", "HEAD"]);

    // `now`: the entry is named by a fragment of its title, the text comes raw from stdin.
    let out = boxed_stdin(
        &fx,
        &["residuals", "now", "cache pol", "--text", "body", "-"],
        "fresh state\n",
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let lines: Vec<&str> = stdout.lines().collect();
    let commit = format!(
        "git add -- {rel} && git commit -m 'docs(trackers): residuals: now {key}' -- {rel}"
    );
    assert_eq!(lines, [key.as_str(), commit.as_str()], "{stdout}");
    let entry = std::fs::read_to_string(fx.root.join(&rel)).unwrap();
    assert!(entry.contains("## Now\n\nfresh state"), "{entry}");
    assert!(entry.contains("## Goal\n\nkeep me\n"), "{entry}");
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head, "no commit");
    assert_eq!(git(&fx.root, &["diff", "--cached", "--name-only"]), "");
    assert_eq!(
        git(&fx.root, &["status", "--porcelain", "--", "docs"]),
        format!("M {rel}")
    );
    // The printed line is runnable and commits that file alone.
    let done = run_printed_commit(&fx, lines[1]);
    assert!(done.status.success(), "{}", text(&done.stderr));
    assert_eq!(
        git(&fx.root, &["show", "--name-only", "--format=%s", "HEAD"]),
        format!("docs(trackers): residuals: now {key}\n\n{rel}")
    );

    // `edit`: one occurrence, by flags.
    let out = boxed(
        &fx,
        &[
            "residuals",
            "edit",
            &key,
            "--old",
            "keep me",
            "--new",
            "kept",
        ],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let commit = format!(
        "git add -- {rel} && git commit -m 'docs(trackers): residuals: edit {key}' -- {rel}"
    );
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        [key.as_str(), commit.as_str()]
    );
    assert!(std::fs::read_to_string(fx.root.join(&rel))
        .unwrap()
        .contains("## Goal\n\nkept\n"));
    assert_eq!(git(&fx.root, &["diff", "--cached", "--name-only"]), "");
    let done = run_printed_commit(&fx, stdout.lines().nth(1).unwrap());
    assert!(done.status.success(), "{}", text(&done.stderr));
    assert_eq!(git(&fx.root, &["status", "--porcelain", "--", "docs"]), "");

    // A `now` on an entry with no `## Now` section adds one.
    let bare = residual_with_body(&fx, "Retry budget", "## Goal\n\ng\n");
    let out = boxed_stdin(
        &fx,
        &["residuals", "now", &bare, "{\"text\": \"started\"}"],
        "",
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let entry = std::fs::read_to_string(fx.root.join(entry_rel(&bare))).unwrap();
    assert!(entry.contains("## Goal\n\ng\n"), "{entry}");
    assert!(entry.contains("## Now\n\nstarted"), "{entry}");

    // An occurrence count other than one refuses, says how many, and writes nothing.
    let before = std::fs::read_to_string(fx.root.join(&rel)).unwrap();
    for (old, says) in [
        ("absent text", "was not found in the entry"),
        ("e", "times in the entry"),
    ] {
        let out = boxed(
            &fx,
            &["residuals", "edit", &key, "--old", old, "--new", "x"],
        );
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{stdout}");
        assert!(stdout.starts_with("NOT DONE — "), "{stdout}");
        assert!(stdout.contains(says), "{stdout}");
        assert_eq!(std::fs::read_to_string(fx.root.join(&rel)).unwrap(), before);
    }
}

const PLAIN: &str = "---\ntitle: Plain\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nBody.\n";

// mutation: print `git commit … -- <path>` without the `git add -- <path> &&` before it.
#[test]
fn the_printed_line_commits_an_entry_that_git_does_not_track_yet() {
    let fx = fixture();
    opt_in(&fx);
    residuals_box(&fx);
    // A box whose readme does not say `commit: new-entries`: `add` leaves its entry untracked.
    let dir = fx.root.join("docs/boxes/plain/plain");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("readme.md"), PLAIN).unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "plain box"]);
    let file = body_file(&fx, "## Goal\n\nkeep me\n");
    let out = boxed(
        &fx,
        &["plain", "add", "--title", "Fresh", "--text", "body", &file],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let key = text(&out.stdout).trim_end().to_string();
    let rel = format!("docs/boxes/plain/plain/{key}.md");
    assert_eq!(
        git(&fx.root, &["status", "--porcelain", "--", "docs"]),
        format!("?? {rel}"),
        "the entry is not tracked"
    );
    for args in [
        vec!["plain", "now", &key, "{\"text\": \"fresh\"}"],
        vec!["plain", "edit", &key, "--old", "keep me", "--new", "kept"],
    ] {
        let out = boxed(&fx, &args);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
        let line = stdout.lines().nth(1).unwrap();
        assert_eq!(stdout.lines().count(), 2, "one line: {stdout}");
        assert!(
            line.starts_with(&format!("git add -- {rel} && git commit -m ")),
            "{line}"
        );
        // A file that a peer staged stays out of the commit.
        std::fs::write(fx.root.join("peer.txt"), "peer\n").unwrap();
        git(&fx.root, &["add", "peer.txt"]);
        let done = run_printed_commit(&fx, line);
        assert!(done.status.success(), "{line}\n{}", text(&done.stderr));
        assert_eq!(
            git(&fx.root, &["show", "--name-only", "--format=", "HEAD"]),
            rel,
            "the commit holds the entry alone"
        );
        assert_eq!(
            git(&fx.root, &["diff", "--cached", "--name-only"]),
            "peer.txt"
        );
        git(&fx.root, &["reset", "-q", "peer.txt"]);
        std::fs::remove_file(fx.root.join("peer.txt")).unwrap();
    }
}

/// The holder record a test process leaves while it holds the project write lock: take the
/// OS-level flock of `.codescout/write.lock`, then write the record that names `holder`, in the
/// order `write_guard::acquire` uses. Dropping the file releases the lock.
fn hold_the_lock(fx: &Fixture, holder: &str) -> std::fs::File {
    use fs4::fs_std::FileExt;
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(fx.root.join(".codescout/write.lock"))
        .unwrap();
    lock.try_lock_exclusive()
        .expect("the test process takes the lock uncontested");
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    std::fs::write(
        fx.root.join(".codescout/write.lock.holder"),
        format!("{now_ms}\t{holder}"),
    )
    .unwrap();
    lock
}

/// Every file of the box `residuals` with its bytes, in path order.
fn residuals_files(fx: &Fixture) -> Vec<(String, Vec<u8>)> {
    let dir = fx.root.join("docs/boxes/residuals/residuals");
    let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            (
                e.file_name().to_string_lossy().into_owned(),
                std::fs::read(e.path()).unwrap(),
            )
        })
        .collect();
    files.sort();
    files
}

/// Run a write verb of `residuals` with the project write lock held by another process: it is
/// refused with exit 2, names the holder, and the box is as it was.
fn assert_a_held_lock_refuses(fx: &Fixture, args: &[&str]) {
    let before = residuals_files(fx);
    let lock = hold_the_lock(fx, "codescout:sid-beta append_entry");
    let out = boxed(fx, args);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}{}", text(&out.stderr));
    assert!(stdout.starts_with("NOT DONE — "), "{stdout}");
    assert!(
        stdout.contains("codescout:sid-beta append_entry"),
        "the refusal names the holder: {stdout}"
    );
    assert_eq!(
        residuals_files(fx),
        before,
        "a refused write changes nothing"
    );
    drop(lock);
}

// mutation: remove the `write_lock::take` call from `write::rewrite_run`; the verb then exits 0.
#[test]
fn core_now_waits_for_the_write_lock_and_names_its_holder() {
    let fx = fixture();
    opt_in(&fx);
    residuals_box(&fx);
    let key = residual_with_body(&fx, "Cache policy", SECTIONS);
    let body = body_file(&fx, "fresh state\n");
    assert_a_held_lock_refuses(&fx, &["residuals", "now", &key, "--text", "body", &body]);
}

// mutation: remove the `write_lock::take` call from `write::rewrite_run`; the verb then exits 0.
#[test]
fn core_edit_waits_for_the_write_lock_and_names_its_holder() {
    let fx = fixture();
    opt_in(&fx);
    residuals_box(&fx);
    let key = residual_with_body(&fx, "Cache policy", SECTIONS);
    assert_a_held_lock_refuses(
        &fx,
        &[
            "residuals",
            "edit",
            &key,
            "--old",
            "keep me",
            "--new",
            "kept",
        ],
    );
}
// mutation: remove the `write_lock::take` call from `write::rewrite_run`; the verb then exits 0.
#[test]
fn core_close_waits_for_the_write_lock_and_names_its_holder() {
    let fx = fixture();
    opt_in(&fx);
    residuals_box(&fx);
    let key = residual_with_body(&fx, "Cache policy", SECTIONS);
    let body = body_file(&fx, "shipped\n");
    assert_a_held_lock_refuses(
        &fx,
        &[
            "residuals",
            "close",
            &key,
            "done",
            "--text",
            "reason",
            &body,
        ],
    );
}

// mutation: leave `close` out of the dispatch of `write` in `src/cli/boxes/mod.rs`; drop the
// terminal-status check from `box_close_with`; drop the `git add -- <path> &&` of the commit line;
// drop the already-closed refusal of `box_close_with`.
#[test]
fn core_close_moves_an_entry_to_a_terminal_status_and_prints_a_commit_line_that_commits_it() {
    let fx = fixture();
    opt_in(&fx);
    residuals_box(&fx);
    let key = residual_with_body(&fx, "Cache policy", SECTIONS);
    let rel = entry_rel(&key);
    let head = git(&fx.root, &["rev-parse", "HEAD"]);

    // The entry is named by a fragment of its title; the reason comes raw from stdin.
    let out = boxed_stdin(
        &fx,
        &[
            "residuals",
            "close",
            "cache pol",
            "done",
            "--text",
            "reason",
            "-",
        ],
        "shipped in 1.2\n",
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let commit = format!(
        "git add -- {rel} && git commit -m 'docs(trackers): residuals: close {key}' -- {rel}"
    );
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        [key.as_str(), commit.as_str()],
        "{stdout}"
    );
    let entry = std::fs::read_to_string(fx.root.join(&rel)).unwrap();
    assert!(entry.contains("\nstatus: done\n"), "{entry}");
    assert!(entry.contains("## Goal\n\nkeep me\n"), "{entry}");
    assert!(
        entry.ends_with("\n## Closed\n\nshipped in 1.2\n"),
        "{entry}"
    );
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head, "no commit");
    assert_eq!(git(&fx.root, &["diff", "--cached", "--name-only"]), "");
    assert_eq!(
        git(&fx.root, &["status", "--porcelain", "--", "docs"]),
        format!("M {rel}")
    );
    // The printed line is runnable and commits that file alone.
    let done = run_printed_commit(&fx, stdout.lines().nth(1).unwrap());
    assert!(done.status.success(), "{}", text(&done.stderr));
    assert_eq!(
        git(&fx.root, &["show", "--name-only", "--format=%s", "HEAD"]),
        format!("docs(trackers): residuals: close {key}\n\n{rel}")
    );

    // An entry that is closed already refuses, whichever terminal status is asked for, and names
    // the status it has.
    let out = boxed(&fx, &["residuals", "close", &key, "done"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(
        stdout.starts_with(&format!(
            "NOT DONE — the entry {key} is closed already: its status is `done`"
        )),
        "{stdout}"
    );
    assert_eq!(git(&fx.root, &["status", "--porcelain", "--", "docs"]), "");

    // A status the readme does not declare terminal refuses and lists the terminal ones.
    let other = residual_with_body(&fx, "Retry budget", "## Goal\n\ng\n");
    let other_rel = entry_rel(&other);
    let before = std::fs::read_to_string(fx.root.join(&other_rel)).unwrap();
    for (status, says) in [
        (
            "open",
            "`open` is a `open` status of box `residuals`, not a terminal one",
        ),
        (
            "blocked",
            "`blocked` is a `blocked` status of box `residuals`, not a terminal one",
        ),
        (
            "bogus",
            "`bogus` is not a status that box `residuals` declares",
        ),
    ] {
        let out = boxed(&fx, &["residuals", "close", &other, status]);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{status}: {stdout}");
        assert!(stdout.starts_with("NOT DONE — "), "{status}: {stdout}");
        assert!(stdout.contains(says), "{status}: {stdout}");
        assert!(
            stdout.contains("close with a terminal status: done"),
            "{status}: {stdout}"
        );
        assert_eq!(
            std::fs::read_to_string(fx.root.join(&other_rel)).unwrap(),
            before,
            "{status}: nothing was written"
        );
    }

    // Without a reason only the status changes.
    let out = boxed(&fx, &["residuals", "close", &other, "done"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let entry = std::fs::read_to_string(fx.root.join(&other_rel)).unwrap();
    let body_of = |text: &str| text[text[3..].find("\n---\n").unwrap() + 8..].to_string();
    assert!(entry.contains("\nstatus: done\n"), "{entry}");
    assert_eq!(body_of(&entry), body_of(&before), "the body is as it was");
}
// mutation: drop the already-closed refusal of `box_close_with` (`src/memory/intent/boxes.rs`); the
// second close then exits 0 and writes the entry again.
#[test]
fn core_close_twice_the_second_is_refused_names_the_status_and_leaves_the_entry_alone() {
    let fx = fixture();
    opt_in(&fx);
    residuals_box(&fx);
    let key = residual_with_body(&fx, "Cache policy", SECTIONS);
    let rel = entry_rel(&key);
    let first = boxed_stdin(
        &fx,
        &["residuals", "close", &key, "done", "--text", "reason", "-"],
        "shipped in 1.2\n",
    );
    assert_eq!(
        first.status.code(),
        Some(0),
        "{}{}",
        text(&first.stdout),
        text(&first.stderr)
    );
    let closed = std::fs::read(fx.root.join(&rel)).unwrap();

    let second = boxed_stdin(
        &fx,
        &["residuals", "close", &key, "done", "--text", "reason", "-"],
        "a second reason\n",
    );

    let stdout = text(&second.stdout);
    assert_eq!(second.status.code(), Some(2), "{stdout}");
    assert!(
        stdout.starts_with(&format!(
            "NOT DONE — the entry {key} is closed already: its status is `done`"
        )),
        "{stdout}"
    );
    assert!(
        stdout.contains("`edit` changes what a closed entry says"),
        "the refusal says what to do instead: {stdout}"
    );
    assert_eq!(
        std::fs::read(fx.root.join(&rel)).unwrap(),
        closed,
        "the entry is byte-identical"
    );
}

// ---- the core `promote` --------------------------------------------------------------------------

const NOTES: &str = "---\ntitle: Notes\ncommit: new-entries\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, promoted: terminal, done: terminal}\ninitial_status: open\n---\nBody.\n";
const LESSONS: &str = "---\ntitle: Lessons\ncommit: new-entries\nlifetime: ledger\nentry_kinds: [lesson]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nBody.\n";

/// The boxes `notes` (declares `promoted: terminal`) and `lessons` beside `residuals` (which does
/// not), all committed, and one entry `Cache rule` in `notes`; its key.
fn promote_boxes(fx: &Fixture) -> String {
    residuals_box(fx);
    for (key, readme) in [("notes", NOTES), ("lessons", LESSONS)] {
        let dir = fx.root.join(format!("docs/boxes/{key}/{key}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("readme.md"), readme).unwrap();
    }
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "boxes"]);
    let file = body_file(fx, "Cache everything.\n");
    let out = boxed(
        fx,
        &[
            "notes",
            "add",
            "--title",
            "Cache rule",
            "--kind",
            "note",
            "--text",
            "body",
            &file,
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    text(&out.stdout).trim_end().to_string()
}

// mutation: leave `promote` out of the dispatch of `write` in `src/cli/boxes/mod.rs`; commit the
// target through `write::file` (a target in a `commit: new-entries` box is committed alone); drop
// either label line; print a line that names one path.
#[test]
fn core_promote_writes_both_ends_and_prints_one_commit_line_that_commits_them_together() {
    let fx = fixture();
    opt_in(&fx);
    let source = promote_boxes(&fx);
    let source_rel = format!("docs/boxes/notes/notes/{source}.md");
    let head = git(&fx.root, &["rev-parse", "HEAD"]);
    // The source was filed today, so a title that equals its own makes the key it has itself (keys
    // are repository-wide): a title that was given is not changed, the target step refuses, and
    // nothing is written.
    let out = boxed(
        &fx,
        &[
            "notes",
            "promote",
            "cache rule",
            "--to",
            "lessons",
            "--title",
            "Cache rule",
        ],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(stdout.contains("keys are repository-wide"), "{stdout}");
    assert_eq!(git(&fx.root, &["status", "--porcelain", "--", "docs"]), "");
    let out = boxed(
        &fx,
        &[
            "notes",
            "promote",
            "cache rule",
            "--to",
            "lessons",
            "--title",
            "Cache lesson",
        ],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines.len(),
        2,
        "the target key and one commit line: {stdout}"
    );
    let target = lines[0];
    let target_rel = format!("docs/boxes/lessons/lessons/{target}.md");
    assert_eq!(
        lines[1],
        format!(
            "git add -- {source_rel} {target_rel} && git commit -m 'docs(trackers): notes: promote {source}' -- {source_rel} {target_rel}"
        )
    );
    // Both ends are written, in the files the box functions write.
    let t = std::fs::read_to_string(fx.root.join(&target_rel)).unwrap();
    assert!(t.contains("title: Cache lesson"), "{t}");
    assert!(
        t.ends_with(&format!(
            "Cache everything.\n\n**Promoted from:** [[{source}]]\n"
        )),
        "{t}"
    );
    let s = std::fs::read_to_string(fx.root.join(&source_rel)).unwrap();
    assert!(s.contains("\nstatus: promoted\n"), "{s}");
    assert!(s.contains(&format!("**Promoted to:** [[{target}]]")), "{s}");
    // Nothing is committed, though the target readme says `commit: new-entries`, and nothing staged.
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head, "no commit");
    assert_eq!(git(&fx.root, &["diff", "--cached", "--name-only"]), "");
    // The line commits the two files in one commit.
    let done = run_printed_commit(&fx, lines[1]);
    assert!(done.status.success(), "{}", text(&done.stderr));
    // `git show` lists the paths in its own order.
    let mut committed: Vec<String> = git(&fx.root, &["show", "--name-only", "--format=", "HEAD"])
        .lines()
        .map(str::to_string)
        .collect();
    committed.sort();
    let mut both = vec![source_rel.clone(), target_rel.clone()];
    both.sort();
    assert_eq!(committed, both);
    // The promoted entry has its target: the box has no finding.
    let out = boxed(&fx, &["notes", "check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    // The entry is closed now: a second promotion refuses and makes no second target.
    let out = boxed(&fx, &["notes", "promote", &source, "--to", "lessons"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stdout));
    assert!(
        text(&out.stdout).contains("closed already"),
        "{}",
        text(&out.stdout)
    );
    assert_eq!(git(&fx.root, &["status", "--porcelain", "--", "docs"]), "");
}

// mutation: let `--to` take the first box that holds a bare name, or compare the source and the
// target as typed (an address and the bare name of one collection then read as two boxes).
#[test]
fn promote_to_an_address() {
    let fx = fixture();
    opt_in(&fx);
    identity_repo(&fx);
    collection_at(&fx, "quality/bugs", NOTES);
    collection_at(&fx, "knowledge/laws", LESSONS);
    collection_at(&fx, "legacy/laws", LESSONS);
    commit_all(&fx);
    let file = body_file(&fx, "Cache everything.\n");
    let out = boxed(
        &fx,
        &[
            "quality/bugs",
            "add",
            "--title",
            "Cache rule",
            "--kind",
            "note",
            "--text",
            "body",
            &file,
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let source = text(&out.stdout).trim_end().to_string();
    // A bare name two boxes hold is refused, naming both, and nothing is written.
    let out = boxed(
        &fx,
        &[
            "quality/bugs",
            "promote",
            &source,
            "--to",
            "laws",
            "--title",
            "Cache lesson",
        ],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(
        stdout.contains("knowledge/laws") && stdout.contains("legacy/laws"),
        "{stdout}"
    );
    assert!(entry_files(&fx, "knowledge/laws").is_empty());
    // The same box by its bare name is the source.
    let out = boxed(&fx, &["quality/bugs", "promote", &source, "--to", "bugs"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(stdout.contains("is the same box as the source"), "{stdout}");
    let out = boxed(
        &fx,
        &[
            "quality/bugs",
            "promote",
            &source,
            "--to",
            "knowledge/laws",
            "--title",
            "Cache lesson",
        ],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let target = stdout.lines().next().unwrap();
    assert_eq!(
        entry_files(&fx, "knowledge/laws"),
        [format!("docs/boxes/knowledge/laws/{target}.md")]
    );
    assert!(entry_files(&fx, "legacy/laws").is_empty());
}

// mutation: drop the retry of `promote::steps`; the call refuses with the collision again and
// writes nothing.
#[test]
fn core_promote_of_an_entry_filed_today_keeps_the_title_and_suffixes_the_key() {
    let fx = fixture();
    opt_in(&fx);
    let source = promote_boxes(&fx);
    let out = boxed(&fx, &["notes", "promote", "cache rule", "--to", "lessons"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let lines: Vec<&str> = stdout.lines().collect();
    // The source key starts with the day it was filed, so the expected key needs no clock.
    assert_eq!(lines[0], format!("{source}-2"), "{stdout}");
    assert!(lines[1].starts_with("git add -- "), "{stdout}");
    assert!(
        lines[2].starts_with("note: ")
            && lines[2].contains(&format!("filed under key `{source}-2` with the full title")),
        "{stdout}"
    );
    let target = std::fs::read_to_string(
        fx.root
            .join(format!("docs/boxes/lessons/lessons/{source}-2.md")),
    )
    .unwrap();
    assert!(target.contains("\ntitle: Cache rule\n"), "{target}");
    let s = std::fs::read_to_string(fx.root.join(format!("docs/boxes/notes/notes/{source}.md")))
        .unwrap();
    assert!(s.contains("\nstatus: promoted\n"), "{s}");
}

// mutation: write the source before the target; skip the target's own check of the kind.
#[test]
fn core_promote_to_a_box_that_refuses_the_kind_leaves_the_source_and_the_target_folder_unchanged() {
    let fx = fixture();
    opt_in(&fx);
    let source = promote_boxes(&fx);
    let source_rel = fx.root.join(format!("docs/boxes/notes/notes/{source}.md"));
    let lessons = fx.root.join("docs/boxes/lessons/lessons");
    let before = std::fs::read(&source_rel).unwrap();
    let head = git(&fx.root, &["rev-parse", "HEAD"]);
    let out = boxed(
        &fx,
        &[
            "notes", "promote", &source, "--to", "lessons", "--kind", "bogus",
        ],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(
        stdout.starts_with(
            "NOT DONE — entry kind \"bogus\" is not declared by box `lessons`. Available kinds are lesson"
        ),
        "{stdout}"
    );
    assert!(stdout.contains("pass `--kind <kind>`"), "{stdout}");
    assert_eq!(
        std::fs::read(&source_rel).unwrap(),
        before,
        "the source is byte-identical"
    );
    assert_eq!(
        std::fs::read_dir(&lessons).unwrap().count(),
        1,
        "only the readme"
    );
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&fx.root, &["status", "--porcelain", "--", "docs"]), "");
}

#[test]
fn core_promote_refuses_a_source_box_that_does_not_declare_promoted_terminal() {
    let fx = fixture();
    opt_in(&fx);
    promote_boxes(&fx);
    let key = residual_with_body(&fx, "Retry budget", "## Goal\n\ng\n");
    let before = std::fs::read(fx.root.join(entry_rel(&key))).unwrap();
    let out = boxed(&fx, &["residuals", "promote", &key, "--to", "lessons"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(
        stdout.starts_with("NOT DONE — box `residuals` does not declare the status `promoted`"),
        "{stdout}"
    );
    assert!(stdout.contains("promoted: terminal"), "{stdout}");
    assert_eq!(
        std::fs::read(fx.root.join(entry_rel(&key))).unwrap(),
        before
    );
    assert_eq!(
        std::fs::read_dir(fx.root.join("docs/boxes/lessons/lessons"))
            .unwrap()
            .count(),
        1,
        "no target was written"
    );
}

// mutation: remove the `write_lock::take` call from `write::add`; the verb then exits 0.
#[test]
fn core_add_waits_for_the_write_lock_and_names_its_holder() {
    let fx = fixture();
    residuals_box(&fx);
    let body = body_file(&fx, "b\n");
    assert_a_held_lock_refuses(
        &fx,
        &[
            "residuals",
            "add",
            "--title",
            "Locked out",
            "--kind",
            "residual",
            "--text",
            "body",
            &body,
        ],
    );
}

/// An entry file of `residuals` written by hand, so the catalog has no row for it.
fn hand_written_entry(fx: &Fixture) -> String {
    let key = "2026-11-20-by-hand";
    std::fs::write(
        fx.root.join(entry_rel(key)),
        format!("---\nentry_kind: residual\ntitle: By hand\nstatus: open\nstatus_since: 2026-11-20\ncreated: 2026-11-20\n---\n{SECTIONS}"),
    )
    .unwrap();
    key.to_string()
}

// E7e-1: an entry file of a checkout that has not opted in is read through the derived index only,
// so `now`, `edit` and `close` on it are refused with the line to commit and write nothing.
// mutation: drop the `derived_checkout_for_read` call of `doc_ref::refuse_read_with_no_index` and
// of `get_derived::subject`: the door refuses first, so only both together bring the old read back.
#[test]
fn core_now_edit_and_close_on_an_entry_file_of_a_checkout_that_has_not_opted_in_are_refused() {
    let fx = fixture();
    residuals_box(&fx);
    let key = hand_written_entry(&fx);
    let before = residuals_files(&fx);
    let body = body_file(&fx, "fresh state\n");
    for args in [
        vec!["residuals", "now", &key, "--text", "body", &body],
        vec![
            "residuals",
            "edit",
            &key,
            "--old",
            "keep me",
            "--new",
            "kept",
        ],
        vec![
            "residuals",
            "close",
            &key,
            "done",
            "--text",
            "reason",
            &body,
        ],
    ] {
        let out = boxed(&fx, &args);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{stdout}{}", text(&out.stderr));
        let first = stdout.lines().next().unwrap();
        assert!(first.starts_with("NOT DONE — "), "{stdout}");
        assert!(
            first.contains("has not opted in") && first.contains("/.codescout/derived.db*"),
            "{stdout}"
        );
        assert_eq!(residuals_files(&fx), before, "nothing was written");
    }
}

#[test]
fn a_now_run_and_its_refusal_are_recorded_as_call_box_rows_with_the_verb_and_the_reason() {
    let fx = fixture();
    opt_in(&fx);
    residuals_box(&fx);
    with_usage_db(&fx);
    let key = residual_with_body(&fx, "Cache policy", SECTIONS);
    let rows_before = box_rows(&fx).len();
    let body = body_file(&fx, "fresh state\n");
    let args = ["residuals", "now", &key, "--text", "body", &body];
    let out = boxed(&fx, &args);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    // An entry that is not there: refused, and the row keeps the reason.
    let missing = ["residuals", "now", "zzz-nothing", "--text", "body", &body];
    let out = boxed(&fx, &[&missing[..], &["--json"][..]].concat());
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stdout));
    let v: serde_json::Value = serde_json::from_str(&text(&out.stdout)).expect("one JSON object");
    let reason = v["not_done"].as_str().unwrap().to_string();
    assert!(
        reason.starts_with("no entry matches \"zzz-nothing\""),
        "{reason}"
    );
    let rows = box_rows(&fx);
    let rows = &rows[rows_before..];
    assert_eq!(rows.len(), 2, "one row per run: {rows:?}");
    let (call, written) = call_and_written_paths(&rows[0]);
    assert_eq!(
        call,
        serde_json::json!({
            "key": "residuals", "verb": "now",
            "args": [key, "--text", "body", body],
        }),
        "{:?}",
        rows[0]
    );
    assert_eq!(
        written,
        [format!("docs/boxes/residuals/residuals/{key}.md")],
        "{:?}",
        rows[0]
    );
    assert_eq!(rows[0].outcome, "success", "{:?}", rows[0]);
    assert_eq!(rows[1].input["verb"], "now", "{:?}", rows[1]);
    assert_eq!(
        rows[1].input["args"],
        serde_json::json!(["zzz-nothing", "--text", "body", body]),
        "`--json` is not recorded: {:?}",
        rows[1]
    );
    assert_eq!(rows[1].outcome, "error", "{:?}", rows[1]);
    assert_eq!(
        rows[1].error_msg.as_deref(),
        Some(format!("exit code 2: {reason}").as_str()),
        "{:?}",
        rows[1]
    );
}
#[test]
fn an_edit_and_a_close_run_and_their_refusals_are_recorded_as_call_box_rows_with_the_verb_and_the_reason(
) {
    let fx = fixture();
    opt_in(&fx);
    residuals_box(&fx);
    with_usage_db(&fx);
    let key = residual_with_body(&fx, "Cache policy", SECTIONS);
    let other = residual_with_body(&fx, "Retry budget", SECTIONS);
    let rows_before = box_rows(&fx).len();
    let body = body_file(&fx, "shipped\n");
    // (the arguments, the reason of the refusal when the run is refused). A refused run is asked
    // for with `--json`, which is not recorded; the reason is the one the answer holds.
    let runs: Vec<(Vec<&str>, bool)> = vec![
        (
            vec![
                "residuals",
                "edit",
                &key,
                "--old",
                "keep me",
                "--new",
                "kept",
            ],
            true,
        ),
        (
            vec![
                "residuals",
                "edit",
                "zzz-nothing",
                "--old",
                "a",
                "--new",
                "b",
            ],
            false,
        ),
        (
            vec![
                "residuals",
                "close",
                &key,
                "done",
                "--text",
                "reason",
                &body,
            ],
            true,
        ),
        (vec!["residuals", "close", &other, "open"], false),
    ];
    let mut reasons = Vec::new();
    for (args, ok) in &runs {
        let mut full = args.clone();
        if !ok {
            full.push("--json");
        }
        let out = boxed(&fx, &full);
        if *ok {
            assert_eq!(
                out.status.code(),
                Some(0),
                "{args:?}: {}",
                text(&out.stdout)
            );
        } else {
            assert_eq!(
                out.status.code(),
                Some(2),
                "{args:?}: {}",
                text(&out.stdout)
            );
            let v: serde_json::Value =
                serde_json::from_str(&text(&out.stdout)).expect("one JSON object");
            reasons.push(v["not_done"].as_str().unwrap().to_string());
        }
    }
    let rows = box_rows(&fx);
    let rows = &rows[rows_before..];
    assert_eq!(rows.len(), runs.len(), "one row per run: {rows:?}");
    let mut refused = reasons.iter();
    for ((args, ok), row) in runs.iter().zip(rows) {
        let (call, written) = call_and_written_paths(row);
        assert_eq!(
            call,
            serde_json::json!({"key": "residuals", "verb": args[1], "args": &args[2..]}),
            "{row:?}"
        );
        if *ok {
            // A run that changed the entry names its file; a refusal names none.
            assert_eq!(
                written,
                [format!("docs/boxes/residuals/residuals/{}.md", args[2])],
                "{row:?}"
            );
            assert_eq!(row.outcome, "success", "{row:?}");
            assert_eq!(row.error_msg, None, "{row:?}");
        } else {
            let reason = refused.next().unwrap();
            assert!(written.is_empty(), "a refusal writes nothing: {row:?}");
            assert_eq!(row.outcome, "error", "{row:?}");
            assert_eq!(
                row.error_msg.as_deref(),
                Some(format!("exit code 2: {reason}").as_str()),
                "{row:?}"
            );
        }
    }
    assert!(reasons[1].contains("not a terminal one"), "{reasons:?}");
}

// ---- `find --meaning` ----------------------------------------------------------------------------

/// The files of the project under `docs/`, with their bytes, in path order.
fn docs_files(fx: &Fixture) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    let mut dirs = vec![fx.root.join("docs")];
    while let Some(dir) = dirs.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            if e.path().is_dir() {
                dirs.push(e.path());
            } else {
                files.push((
                    e.path().display().to_string(),
                    std::fs::read(e.path()).unwrap(),
                ));
            }
        }
    }
    files.sort();
    files
}

// mutation: make `find_by_meaning` take the project write lock; the refusal then names the holder.
// mutation: leave `meaning_run` out of `run`; the synchronous refusal of `--meaning` prints.
// mutation: skip `record_box_run` for a `--meaning` call; the second assertion on the rows is red.
#[test]
fn find_meaning_with_no_semantic_index_ranks_the_folder_and_names_what_was_searched() {
    let fx = fixture();
    box_with_verb(&fx, "note", "print('RAN note')\n");
    std::fs::write(
        fx.root.join("docs/boxes/l/l/2026-11-05-retries.md"),
        "---\nentry_kind: f\ntitle: Retries end late\nstatus: open\nstatus_since: 2026-11-05\ncreated: 2026-11-05\n---\nThe retry budget runs out.\n",
    )
    .unwrap();
    with_usage_db(&fx);
    let docs = docs_files(&fx);
    // A query reads and writes nothing, so a project write lock held by a peer does not stop it.
    let lock = hold_the_lock(&fx, "codescout:sid-beta append_entry");
    let out = boxed(&fx, &["l", "find", "--meaning", "how do retries end"]);
    drop(lock);
    let stdout = text(&out.stdout);
    // Nothing here has an embedding service or a semantic index: the entries are ranked by their
    // words, and the answer says what was searched and that no index answered.
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert!(
        stdout.contains(
            "2026-11-05-retries  open  Retries end late\n1 entry of l ranked for \"how do retries \
             end\" (BM25 + KG fallback over docs/boxes/l/l"
        ),
        "the local ranking answers: {stdout}"
    );
    let notes: Vec<&str> = stdout
        .lines()
        .filter_map(|l| l.strip_prefix("note: "))
        .collect();
    let notes = notes.join("\n");
    for scope in [
        "\"how do retries end\"",
        "no semantic index answered",
        "ranked by their words",
    ] {
        assert!(notes.contains(scope), "{scope:?} missing: {notes}");
    }
    assert!(
        !stdout.contains("sid-beta"),
        "the query took no write lock: {stdout}"
    );
    assert_eq!(docs_files(&fx), docs, "a query writes nothing");

    // The folder path of `find` is the default and needs no index: the same box answers a text.
    let out = boxed(&fx, &["l", "find", "retry"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(
        stdout.contains(
            "2026-11-05-retries  open  Retries end late\n  L8: The retry budget runs out."
        ),
        "{stdout}"
    );

    // One `call:box` row per run, both under the verb `find`; the flag is among the arguments.
    let rows = box_rows(&fx);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(
        rows[0].input,
        serde_json::json!({
            "key": "l", "verb": "find", "args": ["--meaning", "how do retries end"]
        }),
        "{:?}",
        rows[0]
    );
    assert_eq!(rows[0].outcome, "success", "{:?}", rows[0]);
    assert_eq!(rows[1].outcome, "success", "{:?}", rows[1]);
    assert_eq!(rows[1].input["verb"], "find", "{:?}", rows[1]);

    // `--json`: one object, the notes a field of it.
    let out = boxed(&fx, &["l", "find", "--meaning", "q", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let v: serde_json::Value = serde_json::from_str(&text(&out.stdout)).expect("one JSON object");
    assert_eq!(v["shown"], true, "{v}");
    assert!(v["notes"][0].as_str().unwrap().contains("semantic"), "{v}");
}

/// The box `l` of [`box_with_verb`] with one entry, `retries`, committed.
fn box_with_an_entry(fx: &Fixture) {
    box_with_verb(fx, "note", "print('RAN note')\n");
    std::fs::write(
        fx.root.join("docs/boxes/l/l/2026-11-05-retries.md"),
        "---\nentry_kind: f\ntitle: Retries end late\nstatus: open\nstatus_since: 2026-11-05\ncreated: 2026-11-05\n---\nThe retry budget runs out.\n",
    )
    .unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "an entry"]);
}

// mutation: make `is_meaning` true for every `find` (and so `meaning_run` open the context for a
// plain `find`); plain `find` then exits 2 here. The unit test
// `only_a_find_with_meaning_takes_the_async_path_and_a_plain_find_does_not` is red for it too.
#[test]
fn a_plain_find_needs_no_librarian_context_and_find_meaning_in_the_same_setup_does() {
    let fx = fixture();
    box_with_an_entry(&fx);
    // A workspace file that does not parse: the librarian context fails to open.
    let broken = fx.state.path().join("broken-workspace.toml");
    std::fs::write(&broken, "this is [[ not toml").unwrap();
    let env = [("LIBRARIAN_WORKSPACE", broken.as_path())];
    let out = boxed_at_with(&fx, &fx.root, None, &["l", "find", "retry"], &env);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert!(
        stdout.contains(
            "2026-11-05-retries  open  Retries end late\n  L8: The retry budget runs out."
        ),
        "{stdout}"
    );
    // The same setup, `--meaning`: the context is needed, and when it cannot open the entries are
    // ranked by their words and a note says why. The key-less form does the same over every box.
    let out = boxed_at_with(
        &fx,
        &fx.root,
        None,
        &["l", "find", "--meaning", "retry budget"],
        &env,
    );
    let one = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{one}{}", text(&out.stderr));
    let out = boxed_at_with(
        &fx,
        &fx.root,
        None,
        &["find", "--meaning", "retry budget"],
        &env,
    );
    let every = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{every}{}", text(&out.stderr));
    for stdout in [one, every] {
        assert!(
            stdout.contains("2026-11-05-retries  open  Retries end late\n1 entry"),
            "the local ranking answers: {stdout}"
        );
        assert!(
            stdout.contains("note: the semantic query \"retry budget\" could not start, so"),
            "{stdout}"
        );
        assert!(
            stdout.contains("opening librarian tool context"),
            "{stdout}"
        );
    }
}

// mutation: make `read::find_args` take `--limit` and its number as words of the text; the text
// searched is then "--limit 3 retries", nothing matches, and there is no note.
#[test]
fn find_reads_a_meaning_equals_and_ignores_a_limit_without_meaning_and_says_so() {
    let fx = fixture();
    box_with_an_entry(&fx);
    // `--limit` is no flag of a text search: the text is searched, and a note says it was ignored.
    for args in [
        &["l", "find", "--limit", "3", "retries"][..],
        &["l", "find", "--limit=3", "retries"][..],
    ] {
        let out = boxed(&fx, args);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {stdout}");
        assert!(
            stdout.contains("2026-11-05-retries  open  Retries end late"),
            "{args:?}: {stdout}"
        );
        assert!(
            stdout.contains("note: ignored --limit"),
            "{args:?}: the note names what was ignored: {stdout}"
        );
    }
    // `--meaning=retries` is the query of `--meaning`.
    let out = boxed(&fx, &["l", "find", "--meaning=retries"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(
        stdout.contains("note: read --meaning=retries as --meaning retries"),
        "{stdout}"
    );
}

/// An OpenAI-compatible embeddings endpoint on a loopback port, for the life of the test process:
/// every text gets the same vector.
fn embedding_service() -> String {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut length = 0;
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 0) && line != "\r\n" {
                    let lower = line.to_ascii_lowercase();
                    if let Some(n) = lower.strip_prefix("content-length:") {
                        length = n.trim().parse().unwrap();
                    }
                    line.clear();
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let asked: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                let texts = asked["input"].as_array().map_or(1, Vec::len);
                let data: Vec<_> = (0..texts)
                    .map(|i| serde_json::json!({"index": i, "embedding": [1.0, 0.0, 0.0, 0.0]}))
                    .collect();
                let answer = serde_json::json!({"data": data, "model": "m"}).to_string();
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                     Connection: close\r\n\r\n{answer}",
                    answer.len()
                );
            });
        }
    });
    url
}

// mutation: make `read::index_context` open the context of `root` in a linked worktree; the entry
// that only the main checkout holds is then not ranked.
#[test]
fn find_meaning_in_a_linked_worktree_is_answered_by_the_index_of_the_main_checkout() {
    let fx = bare_repo_fixture();
    opt_in_with(&fx, "/.codescout/derived.db*\n");
    box_with_an_entry(&fx);
    let wt = fx.state.path().join("wt");
    git(&fx.root, &["worktree", "add", "-q", wt.to_str().unwrap()]);
    std::fs::write(
        fx.root.join("docs/boxes/l/l/2026-11-06-later.md"),
        "---\nentry_kind: f\ntitle: Filed later in main\nstatus: open\nstatus_since: 2026-11-06\ncreated: 2026-11-06\n---\nBody.\n",
    )
    .unwrap();
    let url = embedding_service();
    let env = [
        ("CODESCOUT_EMBEDDING_URL", std::path::Path::new(&url)),
        ("CODESCOUT_EMBEDDING_MODEL", std::path::Path::new("m")),
    ];
    let mut reindex = box_command_with(&fx, &fx.root, None, &[], &env);
    let envs: Vec<_> = reindex
        .get_envs()
        .map(|(k, v)| (k.to_owned(), v.map(|v| v.to_owned())))
        .collect();
    reindex = Command::new(env!("CARGO_BIN_EXE_codescout"));
    reindex.current_dir(&fx.root).args([
        "call",
        "librarian",
        r#"{"action":"reindex","scope":"project"}"#,
    ]);
    for (name, value) in envs {
        match value {
            Some(value) => reindex.env(name, value),
            None => reindex.env_remove(name),
        };
    }
    let out = reindex.output().unwrap();
    assert!(
        out.status.success(),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );

    let main = std::fs::canonicalize(&fx.root).unwrap();
    for args in [
        &["l", "find", "--meaning", "how do retries end"][..],
        &["find", "--meaning", "how do retries end"][..],
    ] {
        let out = boxed_at_with(&fx, &wt, None, args, &env);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
        for hit in [
            "2026-11-05-retries  open  Retries end late",
            "2026-11-06-later  open  Filed later in main",
            "(semantic index of ",
            &format!("come from the main checkout {};", main.display()),
        ] {
            assert!(stdout.contains(hit), "{hit:?} missing: {stdout}");
        }
    }

    // With no embedder the main checkout cannot answer: the worktree's own entries are ranked.
    let out = boxed_at(
        &fx,
        &wt,
        None,
        &["l", "find", "--meaning", "how do retries end"],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    for scope in [
        "2026-11-05-retries  open  Retries end late",
        "BM25 + KG fallback over docs/boxes/l/l (no semantic index answered)",
        &format!("in the main checkout {}, so", main.display()),
    ] {
        assert!(stdout.contains(scope), "{scope:?} missing: {stdout}");
    }

    // The text search reads the worktree's own box.
    let out = boxed_at(&fx, &wt, None, &["l", "find", "retry"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert!(
        stdout.contains("2026-11-05-retries  open  Retries end late"),
        "{stdout}"
    );
}

// ---- `supersede`, `reaffirm` and `add --anchor` ------------------------------------------------

/// A repository with the boxes `a` and `b` (both hold decisions), `n` (no `superseded` status) and
/// `f` (findings only), `src/lib.rs`, a local identity and no hooks, all committed. It has opted in
/// to the derived index (the committed root `.gitignore` line): an anchor write is a `doc` write
/// (E7c-1).
fn decision_repo() -> Fixture {
    let fx = repo_fixture();
    for (k, v) in [
        ("user.name", "t"),
        ("user.email", "t@example.com"),
        ("commit.gpgsign", "false"),
    ] {
        git(&fx.root, &["config", k, v]);
    }
    let hooks = fx.root.join(".git/no-hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    git(
        &fx.root,
        &["config", "core.hooksPath", hooks.to_str().unwrap()],
    );
    put(&fx, "src/lib.rs", LIB_RS);
    for key in ["a", "b"] {
        put(
            &fx,
            &format!("docs/boxes/{key}/{key}/readme.md"),
            DECISION_BOX,
        );
    }
    put(
        &fx,
        "docs/boxes/n/n/readme.md",
        "---\ntitle: N\nlifetime: ledger\nentry_kinds: [decision]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nBody.\n",
    );
    put(
        &fx,
        "docs/boxes/f/f/readme.md",
        "---\ntitle: F\nlifetime: ledger\nentry_kinds: [finding]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nBody.\n",
    );
    put(&fx, ".gitignore", ".hidden/\n/.codescout/derived.db*\n");
    commit_all(&fx);
    fx
}

/// Files a decision in box `key` with `args` after `add` and returns its key.
fn add_a_decision(fx: &Fixture, key: &str, title: &str, extra: &[&str]) -> String {
    let mut args = vec![
        key, "add", "--kind", "decision", "--title", title, "--text", "body", "-",
    ];
    args.extend_from_slice(extra);
    let out = boxed_stdin(fx, &args, "We decided.\n");
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    shown.lines().next().unwrap().to_string()
}

/// The files under `docs/` and `src/`, by path, with their bytes (`.codescout/` holds the usage
/// database, which every run changes).
fn tracked_snapshot(fx: &Fixture) -> std::collections::BTreeMap<String, Vec<u8>> {
    let mut all = snapshot(&fx.root.join("docs"));
    all.extend(
        snapshot(&fx.root.join("src"))
            .into_iter()
            .map(|(k, v)| (format!("src/{k}"), v)),
    );
    all
}

fn entry_text(fx: &Fixture, box_key: &str, key: &str) -> String {
    std::fs::read_to_string(
        fx.root
            .join(format!("docs/boxes/{box_key}/{box_key}/{key}.md")),
    )
    .unwrap()
}

#[test]
fn core_supersede_across_two_boxes_writes_both_files_and_prints_one_commit_line() {
    let fx = decision_repo();
    let old = add_a_decision(&fx, "a", "Old cache", &[]);
    commit_all(&fx);
    let head = git(&fx.root, &["rev-parse", "HEAD"]);

    let out = boxed_stdin(
        &fx,
        &[
            "b",
            "supersede",
            &old,
            "--title",
            "New cache",
            "--text",
            "body",
            "-",
            "--anchor",
            "src/lib.rs#alpha",
        ],
        "It is faster.\n",
    );

    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    let lines: Vec<&str> = shown.lines().collect();
    assert_eq!(lines.len(), 2, "{shown}");
    let new = lines[0];
    let (new_rel, old_rel) = (
        format!("docs/boxes/b/b/{new}.md"),
        format!("docs/boxes/a/a/{old}.md"),
    );
    assert_eq!(
        lines[1],
        format!(
            "git add -- {new_rel} {old_rel} && git commit -m 'docs(trackers): b: supersede {new}' -- {new_rel} {old_rel}"
        ),
        "{shown}"
    );
    // The new decision, the closed old one, and nothing committed.
    let new_text = entry_text(&fx, "b", new);
    assert!(
        new_text.contains(&format!("\n**Supersedes:** [[{old}]]\n")),
        "{new_text}"
    );
    assert!(new_text.contains("src/lib.rs#alpha sha256:"), "{new_text}");
    let old_text = entry_text(&fx, "a", &old);
    assert!(old_text.contains("\nstatus: superseded\n"), "{old_text}");
    assert!(
        old_text.contains(&format!("## Closed\n\n**Superseded by:** [[{new}]]\n")),
        "{old_text}"
    );
    assert!(old_text.contains("-> superseded"), "{old_text}");
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head, "no commit");
    assert_eq!(git(&fx.root, &["diff", "--cached", "--name-only"]), "");
    // The printed line is runnable and commits the two files alone.
    let done = run_printed_commit(&fx, lines[1]);
    assert!(done.status.success(), "{}", text(&done.stderr));
    assert_eq!(
        git(&fx.root, &["show", "--name-only", "--format=%s", "HEAD"]),
        format!("docs(trackers): b: supersede {new}\n\n{old_rel}\n{new_rel}")
    );
    // The views follow: `a` hides the old decision, and the chain crosses the boxes.
    let hidden = text(&boxed(&fx, &["a", "decisions"]).stdout);
    assert!(hidden.contains("1 hidden"), "{hidden}");
    let chain = text(&boxed(&fx, &["a", "timeline", "--entry", &old]).stdout);
    assert!(
        chain.contains(&format!("[[{old}]] (a) superseded by [[{new}]] (b)")),
        "{chain}"
    );
}

/// The readmes of the templates `memory` and `constitution` name `supersede`, and neither box
/// declares the kind `decision`: the new entry has the kind of the one it replaces.
// mutation: file the new entry as a `decision` again.
#[test]
fn supersede_runs_in_every_box_whose_template_readme_names_it() {
    for (template, address, kind, first) in [
        ("memory", Some("core"), "memory", "new"),
        ("constitution", None, "rule", "active"),
    ] {
        let fx = repo_fixture();
        identity_repo(&fx);
        opt_in(&fx);
        let mut new = vec!["new", template];
        new.extend(address);
        new.extend(["--title", "T"]);
        let made = boxed(&fx, &new);
        assert_eq!(made.status.code(), Some(0), "{}", text(&made.stdout));
        let key = address.unwrap_or(template);
        let body = text(&boxed(&fx, &[key, "--full"]).stdout);
        assert!(body.contains("supersede <old>"), "{template}: {body}");
        commit_all(&fx);
        let added = boxed_stdin(
            &fx,
            &[key, "add", "--title", "Old one", "--text", "body", "-"],
            "Before.\n",
        );
        assert_eq!(added.status.code(), Some(0), "{}", text(&added.stdout));
        let listed = text(&boxed(&fx, &[key, "list"]).stdout);
        let old = listed.split_whitespace().next().unwrap().to_string();

        let out = boxed_stdin(
            &fx,
            &[
                key,
                "supersede",
                &old,
                "--title",
                "New one",
                "--text",
                "body",
                "-",
            ],
            "After.\n",
        );

        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{template}: {shown}");
        let files = files_of_box(&fx, key);
        let of = |title: &str| {
            files
                .iter()
                .find(|(_, t)| t.contains(&format!("title: {title}\n")))
                .unwrap_or_else(|| panic!("{template}: no entry {title}: {files:?}"))
        };
        let (new_key, new_text) = of("New one");
        let (_, old_text) = of("Old one");
        assert!(
            new_text.contains(&format!("entry_kind: {kind}\n")),
            "{new_text}"
        );
        assert!(
            new_text.contains(&format!("\nstatus: {first}\n")),
            "{new_text}"
        );
        assert!(
            new_text.contains(&format!("**Supersedes:** [[{old}]]")),
            "{new_text}"
        );
        assert!(old_text.contains("\nstatus: superseded\n"), "{old_text}");
        assert!(
            old_text.contains(&format!("**Superseded by:** [[{new_key}]]")),
            "{old_text}"
        );
        let check = boxed(&fx, &[key, "check"]);
        assert_eq!(check.status.code(), Some(0), "{}", text(&check.stdout));
    }
}

/// A memory over the cap of its box is split: the commit line names the index entry, each child and
/// the old entry, so what it commits is whole.
// mutation: leave `written.children` empty.
#[test]
fn a_supersede_that_is_split_names_every_file_it_wrote_on_the_commit_line() {
    let fx = repo_fixture();
    identity_repo(&fx);
    opt_in(&fx);
    let made = boxed(&fx, &["new", "memory", "core", "--title", "T"]);
    assert_eq!(made.status.code(), Some(0), "{}", text(&made.stdout));
    let add = ["core", "add", "--title", "Old one", "--text", "body", "-"];
    let added = boxed_stdin(&fx, &add, "Before.\n");
    assert_eq!(added.status.code(), Some(0), "{}", text(&added.stdout));
    commit_all(&fx);
    let old = files_of_box(&fx, "core")
        .into_iter()
        .find(|(_, t)| t.contains("title: Old one\n"))
        .unwrap()
        .0;
    let part = "word ".repeat(1000);
    let body = format!("Intro.\n\n## Part one\n\n{part}\n\n## Part two\n\n{part}\n");

    let supersede = [
        "core",
        "supersede",
        &old,
        "--title",
        "New one",
        "--text",
        "body",
        "-",
    ];
    let out = boxed_stdin(&fx, &supersede, &body);

    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    let line = shown.lines().find(|l| l.contains("git add")).unwrap();
    let status = std::process::Command::new("git")
        .args(["status", "--porcelain", "-uall", "--", "docs/boxes"])
        .current_dir(&fx.root)
        .output()
        .unwrap();
    let wrote = text(&status.stdout);
    assert_eq!(
        wrote.lines().count(),
        4,
        "index, two children, old: {wrote}"
    );
    for changed in wrote.lines() {
        assert!(line.contains(&changed[3..]), "{changed} is not on: {line}");
    }
}

/// The new rule does not take over the `paths` of the old one, which turns a deny into advice: the
/// answer says so, and says nothing when the call gives them.
// mutation: return no notes from `notes_of`.
#[test]
fn a_supersede_says_which_declared_field_of_the_old_entry_the_new_one_lacks() {
    let fx = repo_fixture();
    identity_repo(&fx);
    opt_in(&fx);
    let made = boxed(&fx, &["new", "constitution", "--title", "T"]);
    assert_eq!(made.status.code(), Some(0), "{}", text(&made.stdout));
    let fields = r#""fields":{"paths":["**/solver/**"]}"#;
    let with = |title: &str| format!(r#"{{"title":"{title}","body":"Do it.",{fields}}}"#);
    let key_of = |title: &str| {
        files_of_box(&fx, "constitution")
            .into_iter()
            .find(|(_, t)| t.contains(&format!("title: {title}\n")))
            .unwrap_or_else(|| panic!("no entry {title}"))
            .0
    };
    let added = boxed(&fx, &["constitution", "add", &with("First rule")]);
    assert_eq!(added.status.code(), Some(0), "{}", text(&added.stdout));

    let first = key_of("First rule");
    let kept = boxed(
        &fx,
        &["constitution", "supersede", &first, &with("Second rule")],
    );
    let shown = text(&kept.stdout);
    assert_eq!(kept.status.code(), Some(0), "{shown}");
    assert!(!shown.contains("note:"), "{shown}");

    let second = key_of("Second rule");
    let bare = r#"{"title":"Third rule","body":"Do it."}"#;
    let lost = boxed(&fx, &["constitution", "supersede", &second, bare]);
    let shown = text(&lost.stdout);
    assert_eq!(lost.status.code(), Some(0), "{shown}");
    assert!(
        shown.contains(&format!("note: `{second}` had paths")),
        "{shown}"
    );
}

/// A memory or a law that holds the anchor of a new one can be superseded, so the refusal of `add`
/// offers it, and `supersede` refuses an anchor that another law holds.
// mutation: offer `supersede` for a decision only, or check the anchors of a `decision`.
#[test]
fn a_held_anchor_of_a_memory_or_a_law_offers_supersede_and_binds_it() {
    for (template, key) in [("memory", "core"), ("laws", "laws")] {
        let fx = repo_fixture();
        identity_repo(&fx);
        opt_in(&fx);
        for name in ["one.rs", "two.rs"] {
            std::fs::write(fx.root.join(name), format!("// {name}\n")).unwrap();
        }
        let address = if template == "memory" {
            "core"
        } else {
            "work/laws"
        };
        let made = boxed(&fx, &["new", template, address, "--title", "T"]);
        assert_eq!(made.status.code(), Some(0), "{}", text(&made.stdout));
        commit_all(&fx);
        let add = |title: &str, anchor: &str| {
            let args = [
                key, "add", "--title", title, "--anchor", anchor, "--text", "body", "-",
            ];
            let out = boxed_stdin(&fx, &args, "Text.\n");
            let shown = format!("{}{}", text(&out.stdout), text(&out.stderr));
            (out.status.code(), shown)
        };
        let (code, shown) = add("Parser keeps commas", "one.rs");
        assert_eq!(code, Some(0), "{template}: {shown}");
        let (code, shown) = add("Window repaints", "two.rs");
        assert_eq!(code, Some(0), "{template}: {shown}");
        let old = files_of_box(&fx, key)
            .into_iter()
            .find(|(_, t)| t.contains("title: Parser keeps commas\n"))
            .unwrap()
            .0;

        let (code, shown) = add("Another text", "one.rs");
        assert_eq!(code, Some(2), "{template}: {shown}");
        let offer = format!("codescout box {key} supersede {old} ");
        assert!(shown.contains(&offer), "{template}: {shown}");

        // The anchor of the replaced entry passes to the new one; that of another entry does not.
        for (anchor, code) in [("two.rs", 2), ("one.rs", 0)] {
            let args = [key, "supersede", &old, "--title", "N", "--anchor", anchor];
            let out = boxed(&fx, &args);
            let shown = format!("{}{}", text(&out.stdout), text(&out.stderr));
            assert_eq!(
                out.status.code(),
                Some(code),
                "{template} {anchor}: {shown}"
            );
            let remedy = format!("supersede {old} --distinct-from window-repaints");
            assert_eq!(shown.contains(&remedy), code == 2, "{template}: {shown}");
        }
    }
}

/// The entry files of the one collection called `name`, as `(key, text)`.
fn files_of_box(fx: &Fixture, name: &str) -> Vec<(String, String)> {
    let boxes = fx.root.join("docs/boxes");
    let dir = std::fs::read_dir(&boxes)
        .unwrap()
        .flatten()
        .map(|b| b.path().join(name))
        .find(|d| d.join("readme.md").is_file())
        .unwrap_or_else(|| panic!("no collection {name} under {}", boxes.display()));
    std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.file_name().unwrap() != "readme.md")
        .map(|p| {
            let key = p.file_stem().unwrap().to_str().unwrap().to_string();
            (key, std::fs::read_to_string(p).unwrap())
        })
        .collect()
}

/// The address of a nested category that the memory readme gives stays in the box `memories`.
#[test]
fn the_memory_readme_names_an_address_that_keeps_a_nested_category_in_memories() {
    let fx = repo_fixture();
    opt_in(&fx);
    let made = boxed(&fx, &["new", "memory", "core", "--title", "Core"]);
    assert_eq!(made.status.code(), Some(0), "{}", text(&made.stdout));
    let body = text(&boxed(&fx, &["core", "--full"]).stdout);
    assert!(
        body.contains("`codescout box new memory memories/<group>/<category> --title"),
        "{body}"
    );
    let nested = boxed(
        &fx,
        &["new", "memory", "memories/infra/ci", "--title", "CI"],
    );
    assert_eq!(nested.status.code(), Some(0), "{}", text(&nested.stdout));
    let readme = fx.root.join("docs/boxes/memories/infra/ci/readme.md");
    assert!(readme.is_file(), "{}", text(&nested.stdout));
}

#[test]
fn core_supersede_refuses_with_nothing_written_and_exits_2() {
    let fx = decision_repo();
    let live = add_a_decision(&fx, "a", "Live one", &[]);
    let in_n = add_a_decision(&fx, "n", "In a box without superseded", &[]);
    commit_all(&fx);
    // An anchored file that differs from HEAD.
    put(&fx, "src/lib.rs", &LIB_RS.replace("1", "11"));
    let cases: [(&str, &[&str], &str); 4] = [
        (
            "no entry has the key",
            &["b", "supersede", "2026-01-01-nothing", "--title", "T"],
            "NOT DONE — no entry of this repository has the key `2026-01-01-nothing`",
        ),
        (
            "a box that does not declare superseded",
            &["b", "supersede", &in_n, "--title", "T"],
            "NOT DONE — `{in_n}` cannot be superseded: box `n` does not declare the status `superseded`",
        ),
        (
            "an anchor that differs from HEAD",
            &["b", "supersede", &live, "--title", "T", "--anchor", "src/lib.rs#alpha"],
            "NOT DONE — anchor `src/lib.rs#alpha`: the file differs from HEAD",
        ),
        (
            "a box without superseded as the new box",
            &["n", "supersede", &live, "--title", "T"],
            "NOT DONE — `supersede` cannot file a decision in box `n`",
        ),
    ];
    for (name, args, says) in cases {
        let before = tracked_snapshot(&fx);
        let status = git(&fx.root, &["status", "--porcelain", "--", "docs"]);
        let out = boxed_stdin(&fx, args, "");
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{name}: {shown}");
        assert!(
            shown.starts_with(&says.replace("{in_n}", &in_n)),
            "{name}: {shown}"
        );
        assert!(
            !shown.contains(fx.root.to_str().unwrap()),
            "{name}: {shown}"
        );
        assert_eq!(tracked_snapshot(&fx), before, "{name}: nothing was written");
        assert_eq!(
            git(&fx.root, &["status", "--porcelain", "--", "docs"]),
            status,
            "{name}"
        );
    }
    // The readme line to add is named.
    let out = boxed_stdin(&fx, &["b", "supersede", &in_n, "--title", "T"], "");
    assert!(
        text(&out.stdout).contains("docs/boxes/n/n/readme.md"),
        "{}",
        text(&out.stdout)
    );
}

#[test]
fn core_reaffirm_rehashes_and_a_second_run_on_the_same_day_succeeds() {
    let fx = decision_repo();
    let key = add_a_decision(
        &fx,
        "a",
        "Rely on alpha and beta",
        &[
            "--anchor",
            "src/lib.rs#alpha",
            "--anchor",
            "src/lib.rs#beta",
        ],
    );
    commit_all(&fx);
    // `alpha` changes and is committed: the decision is suspect.
    put(&fx, "src/lib.rs", &LIB_RS.replace("    1\n", "    100\n"));
    commit_all(&fx);
    let before = text(&boxed(&fx, &["a", "decisions"]).stdout);
    assert!(
        before.contains("suspect") && before.contains("anchor src/lib.rs#alpha changed"),
        "{before}"
    );
    let head = git(&fx.root, &["rev-parse", "HEAD"]);

    let out = boxed_stdin(
        &fx,
        &["a", "reaffirm", &key, "--text", "reason", "-"],
        "alpha still returns a number.\n",
    );

    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    let rel = format!("docs/boxes/a/a/{key}.md");
    assert_eq!(
        shown.lines().collect::<Vec<_>>(),
        [
            key.as_str(),
            format!(
                "git add -- {rel} && git commit -m 'docs(trackers): a: reaffirm {key}' -- {rel}"
            )
            .as_str()
        ],
        "{shown}"
    );
    let entry = entry_text(&fx, "a", &key);
    assert!(entry.contains("open confirmed"), "{entry}");
    assert!(entry.contains("## Reaffirmed\n\n"), "{entry}");
    assert!(entry.contains("alpha still returns a number."), "{entry}");
    assert!(entry.contains("src/lib.rs#alpha"), "{entry}");
    assert!(entry.contains("src/lib.rs#beta"), "{entry}");
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head, "no commit");
    let after = text(&boxed(&fx, &["a", "decisions"]).stdout);
    // The decision is made today, so `open since <today>` cannot show that reaffirm moved
    // status_since; the unit tests in src/memory/intent/decisions.rs cover that.
    assert!(
        after.contains("1 in force, 0 suspect")
            && after.contains(&format!(
                "open since {}, fresh:",
                chrono::Utc::now().date_naive()
            )),
        "{after}"
    );

    // The same day again: the status step adds nothing, the anchors changed, and the run succeeds.
    put(&fx, "src/lib.rs", &LIB_RS.replace("    1\n", "    200\n"));
    commit_all(&fx);
    let again = boxed(&fx, &["a", "reaffirm", &key]);
    assert_eq!(
        again.status.code(),
        Some(0),
        "{}{}",
        text(&again.stdout),
        text(&again.stderr)
    );
    let entry = entry_text(&fx, "a", &key);
    assert_eq!(entry.matches("open confirmed").count(), 1, "{entry}");
    let fresh = text(&boxed(&fx, &["a", "decisions"]).stdout);
    assert!(fresh.contains("fresh"), "{fresh}");

    // A decision that left force is refused, with nothing written.
    let old = add_a_decision(&fx, "a", "Soon replaced", &[]);
    let done = boxed_stdin(
        &fx,
        &["a", "supersede", &old, "--title", "Its successor"],
        "",
    );
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stdout));
    let before = tracked_snapshot(&fx);
    let out = boxed(&fx, &["a", "reaffirm", &old]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with(&format!(
            "NOT DONE — `{old}` has left force: its status is `superseded`"
        )),
        "{shown}"
    );
    assert_eq!(tracked_snapshot(&fx), before);
}

#[test]
fn core_reaffirm_names_the_repair_for_a_stored_target_it_cannot_hash() {
    let fx = decision_repo();
    let key = add_a_decision(&fx, "a", "Rely on alpha", &["--anchor", "src/lib.rs#alpha"]);
    commit_all(&fx);
    put(&fx, "src/lib.rs", &LIB_RS.replace("    1\n", "    100\n"));
    let before = tracked_snapshot(&fx);

    let out = boxed(&fx, &["a", "reaffirm", &key]);

    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with("NOT DONE — anchor `src/lib.rs#alpha`: the file differs from HEAD"),
        "{shown}"
    );
    assert!(
        shown.contains(&format!("codescout box a reaffirm {key} --anchor <target>")),
        "{shown}"
    );
    assert_eq!(tracked_snapshot(&fx), before);
}

#[test]
fn core_add_with_an_anchor_is_refused_for_a_kind_other_than_decision() {
    let fx = decision_repo();
    let before = tracked_snapshot(&fx);

    let out = boxed_stdin(
        &fx,
        &[
            "f",
            "add",
            "--title",
            "Seen",
            "--text",
            "body",
            "-",
            "--anchor",
            "src/lib.rs",
        ],
        "Seen it.\n",
    );

    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with("NOT DONE — `--anchor` is only for a kind this box anchors (`decision`), and this entry is of kind `finding`"),
        "{shown}"
    );
    assert_eq!(tracked_snapshot(&fx), before, "nothing was written");
    // A decision takes the anchor, and `help` teaches the verbs.
    let key = add_a_decision(&fx, "a", "Pick", &["--anchor", "src/lib.rs"]);
    assert!(entry_text(&fx, "a", &key).contains("src/lib.rs sha256:"));
    let help = text(&boxed(&fx, &["help", "supersede"]).stdout);
    assert!(
        help.contains("codescout box <key> supersede <old>..."),
        "{help}"
    );
    let help = text(&boxed(&fx, &["help", "reaffirm"]).stdout);
    assert!(
        help.contains("codescout box <key> reaffirm <entry>"),
        "{help}"
    );
}

// ---- `check` and the hot view report suspect decisions --------------------------------------------

#[test]
fn check_reports_a_suspect_decision_in_its_own_box_only() {
    let fx = repo_fixture();
    put(&fx, "docs/boxes/l/l/readme.md", DECISION_BOX);
    put(&fx, "docs/boxes/s/s/readme.md", DECISION_BOX);
    // `a` of box `l` rests on `b` of box `s`, which left force after `a` was set.
    put(
        &fx,
        "docs/boxes/l/l/2026-11-01-a.md",
        &decision_file(
            "A",
            "open",
            "2026-11-01",
            "",
            "**Rests on:** [[2026-11-02-b]]",
        ),
    );
    put(
        &fx,
        "docs/boxes/s/s/2026-11-02-b.md",
        &decision_file(
            "B",
            "superseded",
            "2026-11-02",
            &superseded_on("2026-11-02", "2026-11-10"),
            "",
        ),
    );
    // `c` of box `s` names `a` as where it came from (a backward label), so `a` is loaded into
    // the check of `s` and must still not be a finding of `s`.
    put(
        &fx,
        "docs/boxes/s/s/2026-11-03-c.md",
        &decision_file(
            "C",
            "open",
            "2026-11-03",
            "",
            "**Promoted from:** [[2026-11-01-a]]",
        ),
    );
    commit_all(&fx);

    let out = boxed(&fx, &["l", "check"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{shown}{}", text(&out.stderr));
    assert!(
        shown.contains("- docs/boxes/l/l/2026-11-01-a.md: suspect: rests on [[2026-11-02-b]], which was superseded\n"),
        "{shown}"
    );
    let out = boxed(&fx, &["s", "check"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(shown.contains("no findings."), "{shown}");
    // The same finding in `--json`, as an array of strings.
    let out = boxed(&fx, &["l", "check", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["suspect"].as_array().unwrap().len(), 1, "{v}");
    assert!(v["suspect"][0].is_string(), "{v}");
    assert_eq!(v["supersedes_target_live"], serde_json::json!([]), "{v}");
}

#[test]
fn the_open_view_flags_a_suspect_decision_and_lists_a_suspect_done_decision() {
    let fx = repo_fixture();
    put(&fx, "src/lib.rs", LIB_RS);
    put(&fx, "docs/boxes/l/l/readme.md", DECISION_BOX);
    put(
        &fx,
        "docs/boxes/l/l/2026-11-01-live.md",
        &decision_file(
            "Live",
            "open",
            "2026-11-01",
            &anchors_of(LIB_RS, "src/lib.rs#alpha"),
            "",
        ),
    );
    put(
        &fx,
        "docs/boxes/l/l/2026-11-02-carried.md",
        &decision_file(
            "Carried",
            "done",
            "2026-11-02",
            &format!(
                "closed: 2026-11-03\n{}",
                anchors_of(LIB_RS, "src/lib.rs#beta")
            ),
            "",
        ),
    );
    put(
        &fx,
        "docs/boxes/l/l/2026-11-03-steady.md",
        &decision_file("Steady", "done", "2026-11-03", "closed: 2026-11-03\n", ""),
    );
    commit_all(&fx);
    // Both anchored functions change after the commit.
    put(
        &fx,
        "src/lib.rs",
        &LIB_RS.replace("1\n", "10\n").replace("2\n", "20\n"),
    );

    let out = boxed(&fx, &["l"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(
        shown.contains("- [[2026-11-01-live]] Live: open since 2026-11-01, SUSPECT: anchor src/lib.rs#alpha changed (the file has uncommitted edits)\n"),
        "{shown}"
    );
    assert!(
        shown.contains("- [[2026-11-02-carried]] Carried: done since 2026-11-02, SUSPECT: anchor src/lib.rs#beta changed (the file has uncommitted edits)\n"),
        "a suspect done decision is hot: {shown}"
    );
    assert!(
        !shown.contains("steady"),
        "a done decision that is not suspect is not hot: {shown}"
    );
}

/// `supersede` closes an old decision as `superseded`, and it refuses a box whose readme does not
/// declare that status terminal. A box of this repository that holds decisions must declare it.
#[test]
fn the_decision_boxes_of_this_repository_declare_superseded() {
    use codescout::librarian::lifecycle::{collection, schema::StatusClass};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for dir in [
        "docs/boxes/knowledge/horizon",
        "docs/boxes/runtime/residuals",
        "docs/boxes/runtime/context-migration",
    ] {
        let loaded = collection::load_collection_dir_lenient(root, dir)
            .unwrap_or_else(|e| panic!("{dir}: {e}"));
        let schema = loaded.schema();
        assert_eq!(
            schema.statuses.get("superseded"),
            Some(&StatusClass::Terminal),
            "{dir} declares no `superseded: terminal`: {:?}",
            schema.statuses
        );
        assert!(
            schema.entry_kinds.iter().any(|k| k == "decision"),
            "{dir} does not declare the kind decision: {:?}",
            schema.entry_kinds
        );
    }
}

// ---- `codescout box flush` -------------------------------------------------------------------

/// A fixture whose `.git` is a real repository with one commit and the identity a commit needs
/// (HOME is a scratch directory, so there is no global one). The commit holds `old.md` of a box.
fn flush_fixture() -> Fixture {
    let fx = repo_fixture();
    git(&fx.root, &["config", "user.name", "t"]);
    git(&fx.root, &["config", "user.email", "t@example.com"]);
    let dir = fx.root.join("docs/boxes/bugs/bugs");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("readme.md"),
        "---\ntitle: Bugs\nlifetime: ledger\nentry_kinds: [bug]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\ncommit: batched\n---\n",
    )
    .unwrap();
    std::fs::write(dir.join("old.md"), "old\n").unwrap();
    let frictions = fx.root.join("docs/boxes/frictions/frictions");
    std::fs::create_dir_all(&frictions).unwrap();
    std::fs::write(
        frictions.join("readme.md"),
        "---\ntitle: Frictions\nlifetime: ledger\nentry_kinds: [friction]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\ncommit: batched\n---\n",
    )
    .unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "first"]);
    fx
}

const BUG_A: &str = "docs/boxes/bugs/bugs/a.md";
const FRICTION_F: &str = "docs/boxes/frictions/frictions/f.md";
const BUG_OLD: &str = "docs/boxes/bugs/bugs/old.md";

/// What the batched verbs do for one write: put `text` in `rel`, and append the record of the
/// write to the file of `session` under `.codescout/box/state/batched/`. The blob is written with
/// `git hash-object -w`, as the record format wants; `at` is the fixed 27-character form, and
/// `n` (under 60) orders the records.
fn recorded_write(fx: &Fixture, session: &str, box_key: &str, rel: &str, text: &str, n: u32) {
    let file = fx.root.join(rel);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let pre = if file.exists() {
        git(&fx.root, &["hash-object", "-w", rel])
    } else {
        "absent".to_string()
    };
    std::fs::write(&file, text).unwrap();
    let post = git(&fx.root, &["hash-object", "-w", rel]);
    let dir = fx.root.join(".codescout/box/state/batched");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(".gitignore"), "*\n").unwrap();
    let record = serde_json::json!({
        "box": box_key,
        "path": rel,
        "verb": if pre == "absent" { "new" } else { "edit" },
        "pre": pre,
        "post": post,
        "session": session,
        "pid": null,
        "at": format!("2026-11-22T06:25:{n:02}.000000Z"),
    });
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(format!("{session}.jsonl")))
        .unwrap();
    writeln!(f, "{record}").unwrap();
}

fn session_records(fx: &Fixture, session: &str) -> Option<String> {
    std::fs::read_to_string(
        fx.root
            .join(".codescout/box/state/batched")
            .join(format!("{session}.jsonl")),
    )
    .ok()
}

fn commit_count(fx: &Fixture) -> usize {
    git(&fx.root, &["rev-list", "--count", "HEAD"])
        .parse()
        .unwrap()
}

#[test]
fn box_flush_commits_pending_entries_once() {
    let fx = flush_fixture();
    recorded_write(&fx, "s1", "bugs", BUG_A, "a\n", 1);
    recorded_write(&fx, "s1", "frictions", FRICTION_F, "f\n", 2);
    let before = commit_count(&fx);

    let out = boxed_in(&fx, Some("s1"), &["flush"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown} {}", text(&out.stderr));
    let sha7 = git(&fx.root, &["rev-parse", "--short=7", "HEAD"]);
    assert_eq!(
        shown,
        format!("committed 2 entries in bugs, frictions: {sha7}\n  {BUG_A}\n  {FRICTION_F}\n")
    );
    assert_eq!(commit_count(&fx), before + 1, "one commit");
    assert_eq!(git(&fx.root, &["show", &format!("HEAD:{BUG_A}")]), "a");
    assert_eq!(git(&fx.root, &["show", &format!("HEAD:{FRICTION_F}")]), "f");
    assert_eq!(session_records(&fx, "s1"), None, "the records are gone");
    assert_eq!(
        git(&fx.root, &["status", "--porcelain", "--", "docs"]),
        "",
        "the shared index holds the committed blobs"
    );

    // A second flush finds nothing.
    let again = boxed_in(&fx, Some("s1"), &["flush"]);
    assert_eq!(again.status.code(), Some(0));
    assert_eq!(text(&again.stdout), "nothing to commit\n");
    assert_eq!(commit_count(&fx), before + 1);
}

#[test]
fn box_flush_is_not_a_first_box_call() {
    let fx = flush_fixture();
    recorded_write(&fx, "s1", "bugs", BUG_A, "a\n", 1);
    let out = boxed_in(&fx, Some("s1"), &["flush"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    assert!(
        !text(&out.stdout).contains("box core:"),
        "flush prints no card: {}",
        text(&out.stdout)
    );
    // The next box call is still the session's first: it carries the card.
    let next = boxed_in(&fx, Some("s1"), &[]);
    assert!(
        text(&next.stdout).starts_with("box core:"),
        "flush recorded a first call: {}",
        text(&next.stdout)
    );
}

#[test]
fn two_flushes_at_once_commit_once() {
    let fx = flush_fixture();
    // The shared fixture waits one second for the write lock. Two flushes of 20 records run in
    // parallel here, and under a loaded machine the second one waits longer than that and exits 1
    // ("write lock held ... Held for 1s"). This test is about the commit count, not the wait.
    std::fs::write(
        fx.root.join(".codescout/project.toml"),
        "[project]\nname = \"t\"\n[security]\nwrite_lock_timeout_secs = 30\n",
    )
    .unwrap();
    for i in 0..20u32 {
        recorded_write(
            &fx,
            "s1",
            "bugs",
            &format!("docs/boxes/bugs/bugs/n{i}.md"),
            "x\n",
            i,
        );
    }
    let before = commit_count(&fx);
    let spawn = || {
        box_command(&fx, &fx.root, Some("s1"), &["flush"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    };
    let (one, two) = (spawn(), spawn());
    let outs = [
        one.wait_with_output().unwrap(),
        two.wait_with_output().unwrap(),
    ];
    for o in &outs {
        assert_eq!(
            o.status.code(),
            Some(0),
            "neither fails: {} {}",
            text(&o.stdout),
            text(&o.stderr)
        );
    }
    assert_eq!(commit_count(&fx), before + 1, "one commit in git log");
    let shown: Vec<String> = outs.iter().map(|o| text(&o.stdout)).collect();
    let committed = shown
        .iter()
        .filter(|s| s.starts_with("committed 20 entries in bugs: "))
        .count();
    let nothing = shown.iter().filter(|s| *s == "nothing to commit\n").count();
    assert_eq!((committed, nothing), (1, 1), "{shown:?}");
    assert_eq!(session_records(&fx, "s1"), None);
}

#[test]
fn box_flush_without_a_session_id_is_not_done() {
    let fx = flush_fixture();
    recorded_write(&fx, "s1", "bugs", BUG_A, "a\n", 1);
    let records = session_records(&fx, "s1");
    let before = commit_count(&fx);
    let out = boxed(&fx, &["flush"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with("NOT DONE — flush needs a session id; "),
        "{shown}"
    );
    assert_eq!(shown.lines().count(), 1, "{shown}");
    assert_eq!(commit_count(&fx), before);
    assert_eq!(session_records(&fx, "s1"), records);
    // A flag cannot stand in for the missing environment id.
    let flag = boxed(&fx, &["flush", "--session", "s1"]);
    assert_eq!(flag.status.code(), Some(2), "{}", text(&flag.stdout));
    assert_eq!(commit_count(&fx), before);
    // Under --json the refusal is one object.
    let json = boxed(&fx, &["flush", "--json"]);
    assert_eq!(json.status.code(), Some(2));
    let v: serde_json::Value = serde_json::from_str(&text(&json.stdout)).unwrap();
    assert!(v["not_done"]
        .as_str()
        .unwrap()
        .starts_with("flush needs a session id; "));
}

#[test]
fn box_flush_refuses_a_session_flag_that_differs_from_the_environment() {
    let fx = flush_fixture();
    recorded_write(&fx, "s1", "bugs", BUG_A, "a\n", 1);
    recorded_write(&fx, "s2", "bugs", BUG_OLD, "old two\n", 2);
    let before = commit_count(&fx);
    let out = boxed_in(&fx, Some("s1"), &["flush", "--session", "s2"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with("NOT DONE — flush needs a session id; "),
        "{shown}"
    );
    assert!(
        shown.contains("s1") && shown.contains("s2"),
        "both ids: {shown}"
    );
    assert_eq!(commit_count(&fx), before, "nothing is committed");
    assert!(session_records(&fx, "s1").is_some() && session_records(&fx, "s2").is_some());

    // The flag that repeats the environment id is accepted, in either spelling.
    let same = boxed_in(&fx, Some("s1"), &["flush", "--session", "s1"]);
    assert_eq!(same.status.code(), Some(0), "{}", text(&same.stdout));
    assert!(text(&same.stdout).starts_with("committed 1 entries in bugs: "));
    let equals = boxed_in(&fx, Some("s2"), &["flush", "--session=s2", "--json"]);
    assert_eq!(equals.status.code(), Some(0), "{}", text(&equals.stdout));
    assert_eq!(commit_count(&fx), before + 2);
}

#[test]
fn flush_is_a_reserved_key() {
    let fx = repo_fixture();
    let before = git(&fx.root, &["status", "--porcelain"]);
    let out = boxed(&fx, &["new", "worklog", "flush/flush", "--title", "T"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with(
            "NOT DONE — the box name \"flush\" is reserved (at, batched, changes, decisions, flush, graph, help, merge-entry, migrate, mv, new, relayout, scratch, scripts, target, timeline)"
        ),
        "{shown}"
    );
    assert_eq!(
        git(&fx.root, &["status", "--porcelain"]),
        before,
        "nothing was written"
    );
}

#[test]
fn box_flush_refuses_entry_of_batched_ledger_with_untracked_readme() {
    let fx = flush_fixture();
    let readme = "docs/boxes/untracked/ledger/readme.md";
    let entry = "docs/boxes/untracked/ledger/a.md";
    let dir = fx.root.join("docs/boxes/untracked/ledger");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("readme.md"),
        "---\ntitle: Untracked\nlifetime: ledger\nentry_kinds: [item]\nstatuses: {open: open, done: terminal}\ninitial_status: open\ncommit: batched\n---\n",
    )
    .unwrap();
    recorded_write(&fx, "s1", "untracked/ledger", entry, "a\n", 1);
    let records = session_records(&fx, "s1");
    let before = commit_count(&fx);

    let out = boxed_in(&fx, Some("s1"), &["flush"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown} {}", text(&out.stderr));
    assert!(
        shown.contains(&format!(
            "stuck: {entry}: {readme} is not committed; commit it first"
        )),
        "{shown}"
    );
    assert_eq!(commit_count(&fx), before, "nothing is committed");
    assert_eq!(
        git(&fx.root, &["ls-tree", "--name-only", "HEAD", entry]),
        "",
        "entry is not in HEAD"
    );
    assert_eq!(session_records(&fx, "s1"), records, "the record stays");

    // From a subdirectory the line names the root; at the root it stays short.
    let lead = "commit it first, with its entries: git ";
    assert!(shown.contains(&format!("{lead}add -- {readme}")), "{shown}");
    let sub = fx.root.join("src/deep");
    std::fs::create_dir_all(&sub).unwrap();
    let below = text(&boxed_at(&fx, &sub, Some("s1"), &["flush"]).stdout);
    let root = fx.root.canonicalize().unwrap();
    assert!(
        below.contains(&format!("{lead}-C {} add -- {readme}", root.display())),
        "{below}"
    );

    git(&fx.root, &["add", "--", readme]);
    git(
        &fx.root,
        &["commit", "-q", "-m", "commit readme", "--", readme],
    );
    let after_readme = commit_count(&fx);

    let ok = boxed_in(&fx, Some("s1"), &["flush"]);
    let shown = text(&ok.stdout);
    assert_eq!(ok.status.code(), Some(0), "{shown} {}", text(&ok.stderr));
    assert!(
        shown.starts_with("committed 1 entries in untracked/ledger: "),
        "{shown}"
    );
    assert_eq!(commit_count(&fx), after_readme + 1);
    assert_eq!(git(&fx.root, &["show", &format!("HEAD:{entry}")]), "a");
    assert_eq!(session_records(&fx, "s1"), None);
}

#[test]
fn box_flush_prints_stuck_paths_and_exits_0() {
    let fx = flush_fixture();
    recorded_write(&fx, "s1", "bugs", BUG_A, "a\n", 1);
    // A write by hand after the record: the working file is not what the chain ends with.
    recorded_write(&fx, "s1", "bugs", BUG_OLD, "old edited\n", 2);
    std::fs::write(fx.root.join(BUG_OLD), "old edited by hand\n").unwrap();
    let records = session_records(&fx, "s1").unwrap();
    let out = boxed_in(&fx, Some("s1"), &["flush"]);
    let shown = text(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stuck paths are not errors: {shown}"
    );
    let lines: Vec<&str> = shown.lines().collect();
    assert!(
        lines[0].starts_with("committed 1 entries in bugs: "),
        "{shown}"
    );
    assert_eq!(lines[1], format!("  {BUG_A}"), "{shown}");
    let stuck: Vec<&&str> = lines
        .iter()
        .filter(|l| l.starts_with(&format!("stuck: {BUG_OLD}: ")))
        .collect();
    assert_eq!(stuck.len(), 1, "{shown}");
    assert_eq!(lines.len(), 3, "{shown}");
    // Only the committed path's record is gone.
    let left = session_records(&fx, "s1").unwrap();
    assert!(left.contains(BUG_OLD) && !left.contains(BUG_A), "{left}");
    assert!(records.contains(BUG_A));
}

#[test]
fn box_flush_json_carries_the_report() {
    let fx = flush_fixture();
    recorded_write(&fx, "s1", "bugs", BUG_A, "a\n", 1);
    let out = boxed_in(&fx, Some("s1"), &["flush", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let v: serde_json::Value = serde_json::from_str(&text(&out.stdout)).unwrap();
    let head = git(&fx.root, &["rev-parse", "HEAD"]);
    assert_eq!(v["flush"]["sha"], head.as_str(), "{v}");
    assert_eq!(v["flush"]["committed"], serde_json::json!([BUG_A]));
    assert_eq!(v["flush"]["boxes"], serde_json::json!(["bugs"]));
    assert_eq!(v["flush"]["stuck"], serde_json::json!([]));
    assert_eq!(
        v["sweep"]["committed"],
        serde_json::json!([]),
        "the sweep ran: {v}"
    );
    assert!(v["sweep_error"].is_null(), "{v}");
    // `--json` before the session flag is the same call.
    recorded_write(&fx, "s1", "bugs", BUG_OLD, "old two\n", 3);
    let before = boxed_in(&fx, Some("s1"), &["flush", "--json", "--session", "s1"]);
    assert_eq!(before.status.code(), Some(0), "{}", text(&before.stdout));
    let v: serde_json::Value = serde_json::from_str(&text(&before.stdout)).unwrap();
    assert_eq!(v["flush"]["committed"], serde_json::json!([BUG_OLD]));
}

// mutation: leave the refusal of a linked worktree in `flush::flush_run_at`; the flush then exits 2
// with NOT DONE. Records live in the checkout that wrote them, so a flush in a worktree whose own
// folder holds none changes nothing, and the main checkout's record is not its business.
#[test]
fn flush_in_a_linked_worktree_leaves_the_main_checkouts_records_alone() {
    let fx = flush_fixture();
    recorded_write(&fx, "s1", "bugs", BUG_A, "a\n", 1);
    let wt = fx.state.path().join("wt");
    git(&fx.root, &["worktree", "add", "-q", wt.to_str().unwrap()]);
    let records = session_records(&fx, "s1");
    assert!(records.is_some());
    let before = commit_count(&fx);
    let wt_before = git(&wt, &["rev-parse", "HEAD"]);

    let out = boxed_at(&fx, &wt, Some("s1"), &["flush", "--session", "s1"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert_eq!(
        session_records(&fx, "s1"),
        records,
        "the main checkout's record stays"
    );
    assert_eq!(
        commit_count(&fx),
        before,
        "the main checkout has no new commit"
    );
    assert_eq!(
        git(&wt, &["rev-parse", "HEAD"]),
        wt_before,
        "the worktree has no new commit"
    );

    // The main checkout still flushes the same record.
    let ok = boxed_in(&fx, Some("s1"), &["flush"]);
    assert_eq!(ok.status.code(), Some(0), "{}", text(&ok.stdout));
    assert_eq!(commit_count(&fx), before + 1);
}

// `flush --help` is answered from a linked worktree, as from anywhere.
#[test]
fn flush_help_is_answered_in_a_linked_worktree() {
    let fx = flush_fixture();
    let wt = fx.state.path().join("wt");
    git(&fx.root, &["worktree", "add", "-q", wt.to_str().unwrap()]);
    let out = boxed_at(&fx, &wt, Some("s1"), &["flush", "--help"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(
        shown.starts_with("codescout box flush [--project <root>]"),
        "{shown}"
    );
}

// mutation: leave `flush` out of the names `as_root_verb` never rewrites; a `flush.py` root verb then
// runs in place of the binary's own `codescout box flush`.
#[test]
fn a_root_script_named_flush_does_not_shadow_the_flush_command() {
    let fx = flush_fixture();
    let dir = fx.root.join("docs/boxes/scripts");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("flush.py"),
        "\"\"\"F.\"\"\"\nprint('RAN flush.py')\n",
    )
    .unwrap();
    let out = boxed(&fx, &["flush"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}{}", text(&out.stderr));
    assert!(
        shown.starts_with("NOT DONE — flush needs a session id; "),
        "{shown}"
    );
    assert!(!shown.contains("RAN flush.py"), "{shown}");
}

/// Records one batched entry of the ledger `l` for the session `sid` (`mk` files it) and returns the
/// path of the session's record file.
fn batched_entry_by(fx: &Fixture, sid: &str) -> std::path::PathBuf {
    let out = boxed_in(fx, Some(sid), &["l", "mk"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    fx.root
        .join(format!(".codescout/box/state/batched/{sid}.jsonl"))
}

/// Makes the file look unchanged for two hours: past the quiet hour of the sweep.
fn age(file: &std::path::Path) {
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 3600);
    std::fs::File::options()
        .write(true)
        .open(file)
        .unwrap()
        .set_modified(then)
        .unwrap();
}

// mutation: leave the `pending::read` call out of `open_root` or `open_box`; the root view then has no
// `pending:` line and the box view no `stuck:` line.
#[test]
fn the_views_show_pending_records_and_stuck_paths_through_the_binary() {
    let fx = fixture();
    opt_in(&fx);
    committing_box_as(&fx, "batched");
    let record = batched_entry_by(&fx, "s-view");
    let entry = std::fs::read_to_string(&record).unwrap();
    assert_eq!(entry.lines().count(), 1, "{entry}");

    let root = text(&boxed(&fx, &[]).stdout);
    assert!(
        root.lines()
            .any(|l| l == "pending: 1 records of session s-view"),
        "{root}"
    );
    assert!(!root.contains("stuck:"), "{root}");
    let v: serde_json::Value =
        serde_json::from_str(&text(&boxed(&fx, &["--json"]).stdout)).unwrap();
    assert_eq!(
        v["pending"],
        serde_json::json!([{"session": "s-view", "records": 1}]),
        "{v}"
    );

    // An unrecorded write to the entry breaks its chain: stuck, in the root and in the box view.
    let rel = git(
        &fx.root,
        &["ls-files", "--others", "--exclude-standard", "docs"],
    );
    let rel = rel.lines().next().unwrap().to_string();
    std::fs::write(fx.root.join(&rel), "edited by hand\n").unwrap();
    let root = text(&boxed(&fx, &[]).stdout);
    assert!(root.contains(&format!("stuck: {rel}: ")), "{root}");
    let record: serde_json::Value = serde_json::from_str(entry.trim()).unwrap();
    let post = record["post"].as_str().unwrap();
    let commit = format!("git add -- {rel} && git commit -m 'docs: {rel}' -- {rel}");
    assert!(
        root.contains(&format!(
            "read its `git diff {}`, then: {commit}\n",
            &post[..12]
        )),
        "{root}"
    );
    let whole = format!(
        "read `git diff {post} -- {rel}`, then commit the path by hand to settle it: {commit}"
    );
    let view = text(&boxed(&fx, &["l"]).stdout);
    assert!(view.contains(&whole), "{view}");
    assert_eq!(
        view.trim_end()
            .lines()
            .last()
            .map(|l| l.starts_with(&format!("stuck: {rel}: "))),
        Some(true),
        "{view}"
    );
    let v: serde_json::Value =
        serde_json::from_str(&text(&boxed(&fx, &["l", "--json"]).stdout)).unwrap();
    assert_eq!(v["stuck"][0]["path"], rel.as_str(), "{v}");
    let reason = v["stuck"][0]["reason"].as_str().unwrap();
    assert!(reason.ends_with(&whole), "{v}");
}

// mutation: run `pending::sweep` after the view is built (after the dispatch in `run`): the root
// view then still lists `pending: 1 records of session s-dead`. Leave the sweep out of `run`: nothing
// is committed. A box view never prints `pending:`, so the root view is the one that shows the order.
#[test]
fn a_root_view_sweeps_a_dead_sessions_old_records_before_it_is_built() {
    let fx = fixture();
    opt_in(&fx);
    committing_box_as(&fx, "batched");
    with_skeleton(&fx);
    let record = batched_entry_by(&fx, "s-dead");
    age(&record);
    let head = git(&fx.root, &["rev-parse", "HEAD"]);
    let out = boxed(&fx, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let view = text(&out.stdout);
    assert_ne!(
        git(&fx.root, &["rev-parse", "HEAD"]),
        head,
        "the sweep committed"
    );
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD~1"]), head, "one commit");
    assert!(!record.exists(), "the record is gone");
    assert!(
        !view.contains("records of session s-dead"),
        "the sweep ran before the view: {view}"
    );
    // The sweep block (the `sweep:` line and the indented path under it) closes the view.
    let tail: Vec<&str> = view
        .trim_end()
        .lines()
        .skip_while(|l| !l.starts_with("sweep: "))
        .collect();
    assert_eq!(tail.len(), 2, "the sweep block closes the view: {view}");
    assert!(
        tail[0].starts_with("sweep: committed 1 entries in l: ") && tail[1].starts_with("  docs/"),
        "{view}"
    );
}

// mutation: handle `at` in `run` after `pending::sweep` (or make the skeleton for it) instead of
// before it: the aged record of the dead session is then committed by the `at` call, so `HEAD` moves
// and the record file is gone. Run in a hook after every native call, `at` must never commit, make
// or print anything of the box tree it is not asked about.
#[test]
fn at_runs_before_the_sweep_and_the_skeleton_and_leaves_the_repository_untouched() {
    let fx = fixture();
    opt_in(&fx);
    committing_box_as(&fx, "batched");
    let record = batched_entry_by(&fx, "s-dead");
    age(&record);
    std::fs::create_dir_all(fx.root.join("src")).unwrap();
    std::fs::write(fx.root.join("src/a.rs"), "fn a() {}\n").unwrap();
    let head = git(&fx.root, &["rev-parse", "HEAD"]);
    let log = git(&fx.root, &["log", "--oneline", "--all"]);
    let status = git(
        &fx.root,
        &["status", "--porcelain", "--untracked-files=all"],
    );
    assert!(
        status.contains("docs/boxes/l/l/"),
        "the batched entry waits uncommitted, so a sweep would have work: {status}"
    );
    let skeleton = fx.root.join(".codescout/harness.md");
    assert!(!skeleton.exists(), "no skeleton before the call");

    let file = fx.root.join("src/a.rs");
    let out = boxed(
        &fx,
        &[
            "--json",
            "at",
            file.to_str().unwrap(),
            "--kind",
            "read",
            "--tool",
            "Read",
            "--principal",
            "p",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    serde_json::from_str::<serde_json::Value>(&text(&out.stdout))
        .unwrap_or_else(|e| panic!("stdout is the verb's JSON ({e}): {}", text(&out.stdout)));

    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head, "no commit");
    assert_eq!(git(&fx.root, &["log", "--oneline", "--all"]), log);
    assert_eq!(
        git(
            &fx.root,
            &["status", "--porcelain", "--untracked-files=all"]
        ),
        status,
        "the working tree and the index are as they were"
    );
    assert!(record.exists(), "the dead session's record was not swept");
    assert!(!skeleton.exists(), "no skeleton was made");
    assert!(
        !text(&out.stderr).contains("sweep:"),
        "no sweep line: {}",
        text(&out.stderr)
    );
}

// mutation: print the sweep lines on stdout for every call; a non-view `--json` write call is then not JSON.
#[test]
fn a_call_that_is_not_a_view_gets_its_sweep_lines_on_stderr_only() {
    let fx = fixture();
    opt_in(&fx);
    committing_box_as(&fx, "batched");
    age(&batched_entry_by(&fx, "s-dead"));
    // Read-only `--json` calls never sweep.
    let read_out = boxed(&fx, &["l", "list", "--all", "--json"]);
    assert_eq!(
        read_out.status.code(),
        Some(0),
        "{}",
        text(&read_out.stderr)
    );
    assert!(
        !text(&read_out.stderr).contains("sweep:"),
        "read-only --json must not sweep: {}",
        text(&read_out.stderr)
    );
    // A non-view `--json` write call sweeps and puts its sweep lines on stderr only, keeping stdout JSON.
    let out = boxed_in(
        &fx,
        Some("s-writer"),
        &[
            "--json",
            "l",
            "add",
            r#"{"title":"Next entry","kind":"f","body":"body\n"}"#,
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    serde_json::from_str::<serde_json::Value>(&text(&out.stdout)).unwrap_or_else(|e| {
        panic!(
            "stdout stays the verb's own JSON ({e}): {}",
            text(&out.stdout)
        )
    });
    assert!(
        !text(&out.stdout).contains("sweep:"),
        "{}",
        text(&out.stdout)
    );
    assert!(
        text(&out.stderr).contains("sweep: committed 1 entries in l: "),
        "{}",
        text(&out.stderr)
    );
}

// mutation: leave the `linked_worktree` test in `pending::sweep_at` (a view from a worktree then
// sweeps nothing), or sweep the main checkout's batched folder from a worktree call.
#[test]
fn a_view_in_a_linked_worktree_sweeps_only_that_worktrees_records() {
    let (fx, wt) = opted_in_worktree("commit: batched\n");
    // A dead session's batched add in each checkout, through the binary.
    let add = |dir: &std::path::Path, sid: &str, title: &str| {
        let out = boxed_at(
            &fx,
            dir,
            Some(sid),
            &[
                "l",
                "add",
                &format!(r#"{{"title": "{title}", "kind": "f", "body": "x\n"}}"#),
            ],
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}{}",
            text(&out.stdout),
            text(&out.stderr)
        );
    };
    add(&wt, "s-dead-wt", "Born in the worktree");
    add(&fx.root, "s-dead-main", "Born in main");
    let wt_record = wt.join(".codescout/box/state/batched/s-dead-wt.jsonl");
    let main_record = fx
        .root
        .join(".codescout/box/state/batched/s-dead-main.jsonl");
    age(&wt_record);
    age(&main_record);
    let (main_head, wt_head) = (
        git(&fx.root, &["rev-parse", "HEAD"]),
        git(&wt, &["rev-parse", "HEAD"]),
    );

    let out = boxed_at(&fx, &wt, None, &["l"]);

    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("sweep: committed 1 entries in l: "),
        "{}",
        text(&out.stdout)
    );
    assert_ne!(
        git(&wt, &["rev-parse", "HEAD"]),
        wt_head,
        "the sweep committed on the worktree's branch"
    );
    assert!(!wt_record.exists(), "the worktree's record is gone");
    assert_eq!(
        git(&fx.root, &["rev-parse", "HEAD"]),
        main_head,
        "main did not move"
    );
    assert!(main_record.exists(), "the main checkout's record stays");
}

// ---- the core `end` ------------------------------------------------------------------------------

const WORK_STREAM: &str = "---\ntitle: Work\nlifetime: stream\nentry_kinds: [task]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nexit_when: it ships\n---\nBody.\n";

fn stream_entry(status: &str) -> String {
    format!(
        "---\nentry_kind: task\ntitle: A task\nstatus: {status}\nstatus_since: 2026-11-17\ncreated: 2026-11-17\n---\nDo it.\n"
    )
}

/// A committed stream `work` with one entry of `status`; the repository of `residuals_box`.
fn work_stream(fx: &Fixture, status: &str) {
    residuals_box(fx);
    let dir = fx.root.join("docs/boxes/work/work");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("readme.md"), WORK_STREAM).unwrap();
    std::fs::write(dir.join("2026-11-17-a-task.md"), stream_entry(status)).unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "work stream"]);
}

// mutation: leave `end` out of the dispatch of `write`; move the folder instead of writing the line;
// print a line that commits more than the readme.
#[test]
fn core_end_writes_ended_into_a_finished_streams_readme_and_prints_its_commit_line() {
    let fx = fixture();
    opt_in(&fx);
    work_stream(&fx, "done");
    with_skeleton(&fx);
    // The root view offers it.
    let root = text(&boxed(&fx, &[]).stdout);
    assert!(root.contains("\ncan end: work\n"), "{root}");
    let head = git(&fx.root, &["rev-parse", "HEAD"]);
    let readme = "docs/boxes/work/work/readme.md";
    let before = std::fs::read_to_string(fx.root.join(readme)).unwrap();
    let out = boxed(&fx, &["work", "end"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let today = chrono::Utc::now().date_naive().to_string();
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines[0], format!("{readme}: ended: {today}"), "{stdout}");
    assert_eq!(
        lines[1],
        format!(
            "git add -- {readme} && git commit -m 'docs(trackers): work/work: ended {today}' -- {readme}"
        ),
        "{stdout}"
    );
    // Only the readme changed, by the one line; every file stays where it was.
    let after = std::fs::read_to_string(fx.root.join(readme)).unwrap();
    let added: Vec<&str> = after
        .lines()
        .filter(|l| !before.lines().any(|b| b == *l))
        .collect();
    assert_eq!(added, [format!("ended: {today}")], "{after}");
    assert_eq!(after.replace(&format!("ended: {today}\n"), ""), before);
    assert_eq!(
        git(&fx.root, &["status", "--porcelain", "--", "docs"]),
        format!("M {readme}")
    );
    // Nothing is committed or staged by the verb.
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head, "no commit");
    assert_eq!(git(&fx.root, &["diff", "--cached", "--name-only"]), "");
    // The printed line runs as printed and commits the readme alone.
    let done = run_printed_commit(&fx, lines[1]);
    assert!(done.status.success(), "{}", text(&done.stderr));
    assert_eq!(
        git(&fx.root, &["show", "--name-only", "--format=", "HEAD"]),
        readme
    );
    assert_eq!(git(&fx.root, &["status", "--porcelain", "--", "docs"]), "");
    // The stream has ended: the root no longer offers it, and a second end says so.
    let root = text(&boxed(&fx, &[]).stdout);
    assert!(!root.contains("can end:"), "{root}");
    let again = boxed(&fx, &["work", "end"]);
    assert_eq!(again.status.code(), Some(2), "{}", text(&again.stdout));
    assert!(text(&again.stdout).contains("has ended already"));
}

#[test]
fn core_end_refuses_a_stream_with_an_open_entry_and_moves_nothing() {
    let fx = fixture();
    opt_in(&fx);
    work_stream(&fx, "open");
    with_skeleton(&fx);
    let root = text(&boxed(&fx, &[]).stdout);
    assert!(!root.contains("can end:"), "{root}");
    let out = boxed(&fx, &["work", "end"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(stdout.starts_with("NOT DONE — "), "{stdout}");
    assert!(
        stdout.contains("docs/boxes/work/work/2026-11-17-a-task.md"),
        "{stdout}"
    );
    assert!(
        !std::fs::read_to_string(fx.root.join("docs/boxes/work/work/readme.md"))
            .unwrap()
            .contains("ended:"),
        "nothing written"
    );
    assert_eq!(git(&fx.root, &["status", "--porcelain", "--", "docs"]), "");
    // A ledger is refused too.
    let out = boxed(&fx, &["residuals", "end"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stdout));
    assert!(
        text(&out.stdout).contains("is a ledger"),
        "{}",
        text(&out.stdout)
    );
}

// mutation: let `end` remove the `scripts/` folder of the collection, or keep its state folder.
#[test]
fn end_leaves_the_scripts_folder_and_removes_the_state() {
    let fx = fixture();
    opt_in(&fx);
    work_stream(&fx, "done");
    let verb = fx.root.join("docs/boxes/work/work/scripts/sweep.py");
    std::fs::create_dir_all(verb.parent().unwrap()).unwrap();
    std::fs::write(
        &verb,
        "\"\"\"Sweep.\"\"\"\nimport os\nfrom codescout import box\n\
         open(os.path.join(box.state_dir(), 'seen.json'), 'w').write('{}')\n",
    )
    .unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "a verb"]);
    // A run of the verb writes its state.
    let out = boxed(&fx, &["work", "sweep"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let state = ".codescout/box/state/work/work";
    assert!(fx.root.join(state).join("seen.json").is_file());
    let out = boxed(&fx, &["work", "end"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert!(verb.is_file(), "the verb stays: {stdout}");
    assert!(!fx.root.join(state).exists(), "the state goes: {stdout}");
    assert!(
        stdout.lines().any(|l| l == format!("released: {state}")),
        "{stdout}"
    );
    assert!(!stdout.lines().any(|l| l.starts_with("left:")), "{stdout}");
    assert!(
        !stdout.lines().nth(1).unwrap().contains("scripts"),
        "the commit line holds the readme alone: {stdout}"
    );
}

// mutation: look for the folder of scripts of the root ledger at its old place.
#[test]
fn a_scripts_folder_in_the_root_ledger_folder_never_runs_and_check_says_so() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[]);
    let scripts = fx.root.join("docs/boxes/runtime/runtime/scripts");
    std::fs::create_dir_all(&scripts).unwrap();
    std::fs::write(scripts.join("x.py"), "print('x')\n").unwrap();
    let out = boxed(&fx, &["check"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{shown}");
    assert!(
        shown.contains(
            "docs/boxes/runtime/runtime/scripts/ is a folder of scripts that never run: the scripts of the root box are the files in docs/boxes/scripts/"
        ),
        "{shown}"
    );
}

// ---- key-less verbs act on the root ledger `runtime` -------------------------------------------

/// The root ledger `runtime`, made by `codescout box new runtime`, in a real git repository with
/// everything committed ([`identity_repo`]). `scripts` are root scripts `(stem, text)`, committed
/// with it.
fn runtime_box(fx: &Fixture, scripts: &[(&str, &str)]) {
    identity_repo(fx);
    // A `doc` write needs an opted-in checkout (E7c-1).
    opt_in(fx);
    let out = boxed(fx, &["new", "runtime", "--title", "Runtime"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    let dir = fx.root.join("docs/boxes/scripts");
    for (stem, body) in scripts {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{stem}.py")), body).unwrap();
    }
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "first"]);
}

/// The entry files of the ledger `runtime` (its readme left out), sorted.
fn runtime_entries(fx: &Fixture) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(fx.root.join("docs/boxes/runtime/runtime"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".md") && n != "readme.md")
        .collect();
    out.sort();
    out
}

#[test]
fn keyless_add_files_an_entry_in_runtime() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[]);
    let out = boxed_stdin(
        &fx,
        &[
            "add",
            "--title",
            "Lock wait",
            "--kind",
            "question",
            "--topics",
            "demo",
            "--text",
            "body",
            "-",
        ],
        "The lock waits.\n",
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let entries = runtime_entries(&fx);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(format!("{}.md", stdout.trim_end()), entries[0], "{stdout}");
}

// mutation: drop the note after a root-ledger add (`filed_without_topic` in src/cli/boxes/write.rs); the
// entry is then filed in silence and only a later `check` says it has no topic.
#[test]
fn keyless_add_without_a_topic_files_it_and_says_how_to_give_it_one() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[]);
    let add = |title: &str, extra: &[&str]| {
        let mut words = vec!["add", "--title", title, "--kind", "question"];
        words.extend_from_slice(extra);
        words.extend_from_slice(&["--text", "body", "-"]);
        let out = boxed_stdin(&fx, &words, "b\n");
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        text(&out.stdout)
    };
    // With a topic the answer is the key and nothing else.
    let with = add("With", &["--topics", "lock"]);
    assert!(!with.contains("note:"), "{with}");
    // Without one the entry is filed, the key is the first line, and one note follows it.
    let without = add("Without", &[]);
    let mut lines = without.lines();
    let key = lines.next().unwrap().to_string();
    let note = lines.next().unwrap_or_default();
    assert!(
        runtime_entries(&fx).contains(&format!("{key}.md")),
        "{without}"
    );
    assert!(note.starts_with("note: filed with no topic"), "{without}");
    assert!(note.contains("(in use: lock (1))"), "{without}");
    assert_eq!(lines.next(), None, "{without}");
    // The finding that `check` reports, and the way out that the note gives.
    let check = text(&boxed(&fx, &["check"]).stdout);
    assert!(check.contains("entries with no topic (1)"), "{check}");
    let edit = boxed(&fx, &["edit", &key, r#"{"fields":{"topics":["lock"]}}"#]);
    assert_eq!(edit.status.code(), Some(0), "{}", text(&edit.stderr));
    let check = text(&boxed(&fx, &["check"]).stdout);
    assert!(!check.contains("entries with no topic"), "{check}");
}

// mutation: drop `unfilled_template_note` from `write::add`, or `unfilled_template` from the findings
// of `check`; or report the finding a second time in the root addendum.
#[test]
fn an_add_with_no_body_says_so_and_check_reports_it_until_it_is_filled_or_closed() {
    const NOTE: &str = "no body was given; filed with the unfilled `## Entry template`";
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[]);
    let made = boxed(&fx, &["new", "issues", "bugs/bugs", "--title", "Bugs"]);
    assert_eq!(made.status.code(), Some(0), "{}", text(&made.stdout));
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "the box bugs"]);

    // The root ledger through a key-less call, and a box by its key: (the words before the verb, the
    // address, the words of the add, a terminal status).
    let cases: [(&[&str], &str, &[&str], &str); 2] = [
        (
            &[],
            "runtime/runtime",
            &["--kind", "question", "--topics", "t"],
            "dropped",
        ),
        (
            &["bugs"],
            "bugs/bugs",
            &["--kind", "bug", "--severity", "low"],
            "wontfix",
        ),
    ];
    for (target, address, words, ended) in cases {
        let run = |verb: &str, rest: &[&str]| {
            let mut args = target.to_vec();
            args.push(verb);
            args.extend_from_slice(rest);
            let out = boxed(&fx, &args);
            (out.status.code(), text(&out.stdout))
        };
        let add = |title: &str, more: &[&str]| {
            let mut rest = vec!["--title", title];
            rest.extend_from_slice(words);
            rest.extend_from_slice(more);
            let (code, shown) = run("add", &rest);
            assert_eq!(code, Some(0), "{shown}");
            shown
        };

        // The text answer: the key, then the note with the command that fills the entry.
        // A key is unique in the repository, so each title names its box.
        let shown = add(&format!("{address} one"), &[]);
        let first = shown.lines().next().unwrap().to_string();
        let notes: Vec<&str> = shown.lines().filter(|l| l.contains(NOTE)).collect();
        // It names the box in the words of the call.
        let named = target.first().unwrap_or(&address);
        let fill = format!("codescout box {named} edit <entry> --text body -");
        assert_eq!(notes.len(), 1, "{shown}");
        assert!(notes[0].starts_with("note: "), "{shown}");
        assert!(notes[0].contains(&fill), "{shown}");

        // The same note is in `notes` of `--json`.
        // A relation goes under the template and does not hide it from `check`.
        let shown = add(
            &format!("{address} two"),
            &["--json", "--relates-to", &first],
        );
        let v: serde_json::Value = serde_json::from_str(&shown).expect(&shown);
        let second = v["key"].as_str().unwrap().to_string();
        let notes = v["notes"].as_array().expect(&shown);
        assert_eq!(notes.len(), 1, "{v}");
        assert!(notes[0].as_str().unwrap().contains(NOTE), "{v}");

        // An add with a body has no such note.
        let body = body_file(&fx, "It broke.\n");
        let shown = add(&format!("{address} three"), &["--text", "body", &body]);
        assert!(!shown.contains(NOTE), "{shown}");

        // Both open entries are findings, each once.
        let (code, shown) = run("check", &[]);
        assert_eq!(code, Some(1), "{shown}");
        assert!(shown.contains("unfilled entry template (2):"), "{shown}");
        for key in [&first, &second] {
            let line = format!("- {key}: the body is still the unfilled `## Entry template`");
            assert_eq!(shown.matches(&line).count(), 1, "{shown}");
            let fill = format!("codescout box {address} edit {key} --text body -");
            assert!(shown.contains(&fill), "{shown}");
        }
        let (code, shown) = run("check", &["--json"]);
        assert_eq!(code, Some(1), "{shown}");
        let v: serde_json::Value = serde_json::from_str(&shown).expect(&shown);
        // The root check puts the ledger's own report under `findings`.
        let own = if target.is_empty() {
            &v["findings"]
        } else {
            &v
        };
        assert_eq!(
            own["unfilled_template"],
            serde_json::json!([first, second]),
            "{v}"
        );

        // The command of the finding fills one; a close ends the other.
        let filled = run("edit", &[&first, "--text", "body", &body]);
        assert_eq!(filled.0, Some(0), "{}", filled.1);
        let (_, shown) = run("check", &[]);
        assert!(shown.contains("unfilled entry template (1):"), "{shown}");
        let closed = run("close", &[&second, ended, "not needed"]);
        assert_eq!(closed.0, Some(0), "{}", closed.1);
        let (code, shown) = run("check", &[]);
        assert_eq!(code, Some(0), "{shown}");
        assert!(shown.contains("no findings."), "{shown}");
    }
}

// mutation: drop `superseded: terminal` from the `runtime` template; the key-less `supersede` then
// refuses with "box `runtime` does not declare the status `superseded`".
#[test]
fn keyless_supersede_replaces_a_decision_of_runtime_and_reaffirm_keeps_one() {
    let fx = fixture();
    opt_in(&fx);
    opt_in(&fx);
    runtime_box(&fx, &[]);
    let filed = |title: &str| {
        let out = boxed_stdin(
            &fx,
            &[
                "add", "--title", title, "--kind", "decision", "--topics", "demo", "--text",
                "body", "-",
            ],
            "We decide.\n",
        );
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        text(&out.stdout).trim_end().to_string()
    };
    let old = filed("Old call");
    let out = boxed_stdin(
        &fx,
        &["supersede", &old, "--title", "New call"],
        "We changed.\n",
    );
    let shown = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert_eq!(out.status.code(), Some(0), "{shown}");
    let ledger = fx.root.join("docs/boxes/runtime/runtime");
    let old_text = std::fs::read_to_string(ledger.join(format!("{old}.md"))).unwrap();
    assert!(old_text.contains("\nstatus: superseded\n"), "{old_text}");
    assert_eq!(runtime_entries(&fx).len(), 2, "{:?}", runtime_entries(&fx));
    // The successor is in force: a key-less `reaffirm` reaches it.
    let new = runtime_entries(&fx)
        .into_iter()
        .map(|f| f.trim_end_matches(".md").to_string())
        .find(|k| *k != old)
        .unwrap();
    let out = boxed(&fx, &["reaffirm", &new]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
}

#[test]
fn runtime_add_is_the_same_write() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[]);
    let body = body_file(&fx, "b\n");
    let add = |words: &[&str]| {
        let out = boxed(&fx, words);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}{}",
            text(&out.stdout),
            text(&out.stderr)
        );
        text(&out.stdout).trim_end().to_string()
    };
    let keyed = add(&[
        "runtime", "add", "--title", "X", "--kind", "note", "--topics", "demo", "--text", "body",
        &body,
    ]);
    let keyless = add(&[
        "add", "--title", "Y", "--kind", "note", "--topics", "demo", "--text", "body", &body,
    ]);
    // Both land in the ledger's folder, with the same frontmatter keys.
    assert_eq!(runtime_entries(&fx), {
        let mut both = vec![format!("{keyed}.md"), format!("{keyless}.md")];
        both.sort();
        both
    });
    let keys_of = |key: &str| -> Vec<String> {
        let entry =
            std::fs::read_to_string(fx.root.join(format!("docs/boxes/runtime/runtime/{key}.md")))
                .unwrap();
        let front = entry.split("\n---").next().unwrap();
        let mut keys: Vec<String> = front
            .lines()
            .filter_map(|l| l.split_once(':').map(|(k, _)| k))
            .filter(|k| !k.is_empty() && !k.starts_with([' ', '-']))
            .map(str::to_string)
            .collect();
        keys.sort();
        keys
    };
    assert_eq!(keys_of(&keyed), keys_of(&keyless));
    assert!(keys_of(&keyed).contains(&"status".to_string()));
}

#[test]
fn keyless_add_takes_json_and_a_trailing_json_flag() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[]);
    let out = boxed(
        &fx,
        &[
            "add",
            r#"{"title":"T","kind":"note","body":"b\n","fields":{"topics":["gate"]}}"#,
            "--json",
        ],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert_eq!(stdout.lines().count(), 1, "{stdout}");
    let v: serde_json::Value = serde_json::from_str(&stdout).expect("one JSON object");
    assert_eq!(v["box"], "runtime/runtime", "{v}");
    let key = v["key"].as_str().expect("the new key").to_string();
    let entry =
        std::fs::read_to_string(fx.root.join(format!("docs/boxes/runtime/runtime/{key}.md")))
            .unwrap();
    let front = entry.split("\n---").next().unwrap();
    assert!(
        front.contains("topics: [gate]") || front.contains("topics:\n- gate"),
        "{entry}"
    );
    // The flags in the place of the JSON, the `--json` last.
    let body = body_file(&fx, "b\n");
    let out = boxed(
        &fx,
        &[
            "add", "--title", "T2", "--kind", "note", "--text", "body", &body, "--json",
        ],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let v: serde_json::Value = serde_json::from_str(&stdout).expect("one JSON object");
    assert_eq!(v["box"], "runtime/runtime", "{v}");
}

// clap reads `--json` before the verb's first argument as the flag of `box`, and a later one
// lands among the verb's arguments, where a core verb reads it: both orders print one object.
#[test]
fn keyless_add_takes_a_leading_json_flag() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[]);
    let body = body_file(&fx, "b\n");
    let out = boxed(
        &fx,
        &[
            "add", "--json", "--title", "T", "--kind", "note", "--text", "body", &body,
        ],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert_eq!(stdout.lines().count(), 1, "{stdout}");
    let v: serde_json::Value = serde_json::from_str(&stdout).expect("one JSON object");
    assert_eq!(
        (v["done"].as_bool(), v["box"].as_str()),
        (Some(true), Some("runtime/runtime")),
        "{v}"
    );
    assert_eq!(runtime_entries(&fx).len(), 1);
}

#[test]
fn the_project_flag_names_the_repository_before_and_after_the_keyless_verb() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[]);
    let root = fx.root.to_str().unwrap();
    let body = body_file(&fx, "b\n");
    // From a folder outside the repository: `--project` names it.
    let out = boxed_at(
        &fx,
        fx.state.path(),
        None,
        &[
            "--project",
            root,
            "add",
            "--title",
            "T",
            "--kind",
            "note",
            "--topics",
            "demo",
            "--text",
            "body",
            &body,
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    assert_eq!(runtime_entries(&fx).len(), 1);
    // After the verb's arguments it is read as the flag of `box` when it names a directory, and the
    // call writes, as it does before the verb.
    let out = boxed(
        &fx,
        &[
            "add",
            "--title",
            "T2",
            "--kind",
            "note",
            "--topics",
            "demo",
            "--text",
            "body",
            &body,
            "--project",
            root,
        ],
    );
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(
        !shown.contains("note:"),
        "an exact reading needs no note: {shown}"
    );
    assert_eq!(runtime_entries(&fx).len(), 2, "the entry is filed");
    // Before the verb's first argument clap takes it as the flag of `box`, as it does in
    // `codescout box runtime add --project <dir> …`: the call names its repository and writes.
    let out = boxed_at(
        &fx,
        fx.state.path(),
        None,
        &[
            "add",
            "--project",
            root,
            "--title",
            "T3",
            "--kind",
            "note",
            "--topics",
            "demo",
            "--text",
            "body",
            &body,
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    assert_eq!(runtime_entries(&fx).len(), 3);
}

#[test]
fn old_forms_are_unchanged() {
    let fx = fixture();
    residuals_box(&fx);
    let out = boxed(&fx, &["residuals", "--json"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    let v: serde_json::Value = serde_json::from_str(&stdout).expect("one JSON object");
    assert_eq!(
        (v["shown"].as_bool(), v["key"].as_str()),
        (Some(true), Some("residuals")),
        "{v}"
    );
    let out = boxed(&fx, &["--help"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("Usage: codescout box"), "{stdout}");
    assert!(stdout.contains("Project root override"), "{stdout}");
    // The key's help says what a key-less word does at head: a core verb acts on the root ledger,
    // a root script runs as a root verb.
    assert!(
        !stdout.contains("root script in its place acts on the root ledger"),
        "{stdout}"
    );
    assert!(stdout.contains("runs as a root verb"), "{stdout}");
    let out = boxed(&fx, &["frobnicate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(
        stdout.starts_with("NOT SHOWN — no collection \"frobnicate\""),
        "{stdout}"
    );
    // A verb of a live box with a trailing `--json`: one object, as before.
    let out = boxed(&fx, &["residuals", "list", "--json"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    let v: serde_json::Value = serde_json::from_str(&stdout).expect("one JSON object");
    assert_eq!(
        (v["shown"].as_bool(), v["key"].as_str()),
        (Some(true), Some("residuals")),
        "{v}"
    );
    // An unknown flag in the verb's place is a verb the box does not have: one refusal line.
    let out = boxed(&fx, &["residuals", "--unknown"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}{}", text(&out.stderr));
    assert!(stdout.starts_with("NOT DONE — "), "{stdout}");
    assert!(stdout.contains("no verb \"--unknown\""), "{stdout}");
    assert_eq!(stdout.lines().count(), 1, "{stdout}");
}

// mutation: let `root::root_form` move a root script stem to `runtime`; with no root ledger the
// key-less run then refuses with the remedy instead of printing `hi`.
#[test]
fn a_root_script_runs_without_a_key() {
    // With the root ledger.
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[("hello", "print('hi')\n")]);
    let head = git(&fx.root, &["rev-parse", "HEAD"]);
    let out = boxed(&fx, &["hello"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "hi\n");
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head, "no commit");
    // With no root ledger: a root script is a root verb and needs none.
    let fx = fixture();
    identity_repo(&fx);
    let dir = fx.root.join("docs/boxes/scripts");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("hello.py"), "print('hi')\n").unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "first"]);
    let out = boxed(&fx, &["hello"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    assert_eq!(text(&out.stdout), "hi\n");
}

// mutation: drop `as_root_verb` from `moved` (the key-less word is then read as a box key and
// refused NOT SHOWN), or let `root_form` move the script stem (the key-less run then gets the box
// variables of `runtime` and a row with key `runtime`).
#[test]
fn a_keyless_root_script_is_a_root_verb_and_the_runtime_form_is_a_verb_of_the_ledger() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(
        &fx,
        &[(
            "hello",
            "import os\nprint('box=' + os.environ.get('CODESCOUT_BOX_KEY', 'none'))\n",
        )],
    );
    with_usage_db(&fx);
    let head = git(&fx.root, &["rev-parse", "HEAD"]);
    // Key-less: the root-verb path, with no box variables, no commit step and a `null` key.
    let out = boxed(&fx, &["hello"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "box=none\n");
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head, "no commit");
    let rows = box_rows(&fx);
    let last = rows.last().expect("a row");
    assert_eq!(last.input["key"], serde_json::Value::Null, "{last:?}");
    assert_eq!(last.input["verb"], "hello", "{last:?}");
    // Keyed: a verb of the root ledger, which gets the box variables of `runtime`, its address.
    let out = boxed(&fx, &["runtime", "hello"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "box=runtime/runtime\n");
    let rows = box_rows(&fx);
    let last = rows.last().expect("a row");
    assert_eq!(last.input["key"], "runtime", "{last:?}");
    assert_eq!(last.input["verb"], "hello", "{last:?}");
}

// mutation: drop the root ledger from `names::scripts_rel` (the keyed form then finds no script),
// or run a key-less root script through the box commit step (its entry is then committed too).
#[test]
fn the_runtime_form_of_a_root_script_commits_its_entry_and_the_keyless_form_does_not() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(
        &fx,
        &[(
            "mk",
            "import sys\nimport codescout\n\
             codescout.doc.create(collection='runtime', kind='note', title=sys.argv[1])\n",
        )],
    );
    // `codescout box runtime mk`: a verb of the root ledger, whose readme says
    // `commit: new-entries`, so the entry it created is committed.
    let head = git(&fx.root, &["rev-parse", "HEAD"]);
    let out = boxed(&fx, &["runtime", "mk", "Keyed"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD~1"]), head, "one commit");
    let files = git(&fx.root, &["show", "--name-only", "--format=", "HEAD"]);
    assert!(
        files.trim().starts_with("docs/boxes/runtime/runtime/")
            && files.trim().ends_with("-keyed.md"),
        "{files}"
    );
    assert_eq!(git(&fx.root, &["status", "--porcelain", "--", "docs"]), "");
    // `codescout box mk`: a root verb, with no commit step: the entry stays in the working tree.
    let head = git(&fx.root, &["rev-parse", "HEAD"]);
    let out = boxed(&fx, &["mk", "Keyless"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head, "no commit");
    let status = git(&fx.root, &["status", "--porcelain", "--", "docs"]);
    assert!(
        status.starts_with("?? docs/boxes/runtime/runtime/")
            && status.trim().ends_with("-keyless.md"),
        "{status}"
    );
}

#[test]
fn keyless_without_a_runtime_ledger_names_the_remedy() {
    let fx = repo_fixture();
    // A first `add` makes the ledger; every other write names the call that makes it.
    let out = boxed(&fx, &["close", "x", "done"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}{}", text(&out.stderr));
    assert_eq!(
        shown,
        "NOT DONE — this repository has no root ledger; make it with: codescout box new runtime --title Runtime\n"
    );
    assert!(!fx.root.join("docs/boxes").exists(), "nothing written");
    // The sync path (a read) and the semantic search refuse the same way; the help of a key-less
    // verb needs no ledger.
    for words in [&["list"][..], &["show", "x"][..]] {
        let out = boxed(&fx, words);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{words:?}: {shown}");
        assert!(
            shown.starts_with("NOT DONE — this repository has no root ledger;"),
            "{words:?}: {shown}"
        );
    }
    // `find --meaning` with no key searches every box: with no box to search it says so and exits 0.
    let out = boxed(&fx, &["find", "--meaning", "q"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(
        shown.starts_with("0 entries ranked for \"q\" (semantic index of 0 boxes;"),
        "{shown}"
    );
    let out = boxed(&fx, &["add", "--help"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(shown.starts_with("codescout box <key> add"), "{shown}");
}

/// The ledger `runtime` with an entry titled `Lock wait`, and a second ledger `aa` with one entry
/// titled `lock wait elsewhere`, written beside it.
fn aa_box_with_a_lock_entry(fx: &Fixture) {
    runtime_box(fx, &[]);
    let added = boxed_stdin(
        fx,
        &[
            "add",
            "--title",
            "Lock wait",
            "--kind",
            "note",
            "--text",
            "body",
            "-",
        ],
        "The lock waits.\n",
    );
    assert_eq!(
        added.status.code(),
        Some(0),
        "{}{}",
        text(&added.stdout),
        text(&added.stderr)
    );
    let dir = fx.root.join("docs/boxes/aa/aa");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("readme.md"),
        "---\ntitle: A\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n---\nBox aa.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("2026-11-10-lock.md"),
        "---\nentry_kind: f\ntitle: lock wait elsewhere\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n---\n",
    )
    .unwrap();
}

#[test]
fn keyless_find_searches_every_box_and_runtime_find_only_the_ledger() {
    let fx = fixture();
    opt_in(&fx);
    aa_box_with_a_lock_entry(&fx);

    let out = boxed(&fx, &["find", "lock"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(
        shown
            .lines()
            .any(|l| l == "aa  2026-11-10-lock  open  lock wait elsewhere"),
        "{shown}"
    );
    assert!(
        shown
            .lines()
            .any(|l| l.starts_with("runtime  ") && l.ends_with("  Lock wait")),
        "{shown}"
    );
}

#[test]
fn regression_box_show_root_miss_teaches_the_scoped_read_after_find() {
    let fx = fixture();
    aa_box_with_a_lock_entry(&fx);

    let found = boxed(&fx, &["find", "lock"]);
    assert_eq!(found.status.code(), Some(0), "{}", text(&found.stderr));
    assert!(text(&found.stdout).contains("aa  2026-11-10-lock"));

    // One entry of one other collection fits: the keyless show opens it and says which.
    let shown = boxed(&fx, &["show", "2026-11-10-lock"]);
    let opened = text(&shown.stdout);
    assert_eq!(shown.status.code(), Some(0), "{opened}");
    assert_eq!(opened.lines().next(), Some("understood: aa/aa"), "{opened}");
    assert!(opened.contains("2026-11-10-lock"), "{opened}");
    let scoped = boxed(&fx, &["aa/aa", "show", "2026-11-10-lock"]);
    assert_eq!(scoped.status.code(), Some(0), "{}", text(&scoped.stdout));
    assert_eq!(
        opened.lines().skip(1).collect::<Vec<_>>(),
        text(&scoped.stdout).lines().collect::<Vec<_>>()
    );

    // No collection holds it: the miss still teaches the scoped read.
    let missed = boxed(&fx, &["show", "2026-11-10-nowhere"]);
    let hint = text(&missed.stdout);
    assert_eq!(missed.status.code(), Some(2), "{hint}");
    assert!(hint.contains("runtime/runtime"), "{hint}");
    assert!(hint.contains("codescout box find"), "{hint}");
    assert!(
        hint.contains("codescout box <box>/<collection> show"),
        "{hint}"
    );
}

#[test]
fn a_keyless_show_of_a_key_two_collections_hold_is_refused_with_both_addresses() {
    let fx = fixture();
    aa_box_with_a_lock_entry(&fx);
    let dir = fx.root.join("docs/boxes/bb/bb");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("readme.md"),
        "---\ntitle: B\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n---\nBox bb.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("2026-11-10-lock.md"),
        "---\nentry_kind: f\ntitle: lock wait again\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n---\n",
    )
    .unwrap();

    let out = boxed(&fx, &["show", "2026-11-10-lock"]);
    let hint = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{hint}");
    assert!(hint.contains("aa/aa"), "{hint}");
    assert!(hint.contains("bb/bb"), "{hint}");
}

/// An entry file `<key>.md` of the collection `<box>/<box>` of the fixture, in `status` (made with
/// its readme when the collection has none).
fn put_entry(fx: &Fixture, box_key: &str, key: &str, title: &str, status: &str) {
    let dir = fx.root.join("docs/boxes").join(box_key).join(box_key);
    std::fs::create_dir_all(&dir).unwrap();
    let readme = dir.join("readme.md");
    if !readme.exists() {
        std::fs::write(
            readme,
            format!("---\ntitle: {box_key}\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {{open: open, fixed: terminal}}\ninitial_status: open\n---\nBox {box_key}.\n"),
        )
        .unwrap();
    }
    std::fs::write(
        dir.join(format!("{key}.md")),
        format!("---\nentry_kind: f\ntitle: {title}\nstatus: {status}\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n---\n"),
    )
    .unwrap();
}

#[test]
fn a_keyless_show_tied_inside_one_collection_names_the_tied_entries() {
    let fx = fixture();
    runtime_box(&fx, &[]);
    put_entry(&fx, "aa", "2026-11-12-zork-one", "first zork", "open");
    put_entry(&fx, "aa", "2026-11-12-zork-two", "second zork", "open");

    let out = boxed(&fx, &["show", "zork"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(shown.contains("2026-11-12-zork-one"), "{shown}");
    assert!(shown.contains("2026-11-12-zork-two"), "{shown}");
    assert!(shown.contains("understood: aa/aa"), "{shown}");
    assert!(!shown.contains("several collections"), "{shown}");
}

#[test]
fn a_keyless_show_of_an_exact_key_beats_a_longer_key_of_another_collection() {
    let fx = fixture();
    aa_box_with_a_lock_entry(&fx);
    put_entry(
        &fx,
        "bb",
        "2026-11-10-lock-again",
        "lock wait again",
        "open",
    );

    let out = boxed(&fx, &["show", "2026-11-10-lock"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert_eq!(shown.lines().next(), Some("understood: aa/aa"), "{shown}");
}

#[test]
fn a_keyless_show_ranks_the_deciding_rule_above_liveness_across_collections() {
    let fx = fixture();
    runtime_box(&fx, &[]);
    // aa holds the exact key in a terminal entry (rule 0); bb holds a longer key in a live one
    // (rule 1). The rule decides before liveness does, so the exact key is the one meant.
    put_entry(&fx, "aa", "2026-11-10-lock", "lock wait", "fixed");
    put_entry(
        &fx,
        "bb",
        "2026-11-10-lock-again",
        "lock wait again",
        "open",
    );

    let out = boxed(&fx, &["show", "2026-11-10-lock"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert_eq!(shown.lines().next(), Some("understood: aa/aa"), "{shown}");
}

#[test]
fn a_keyless_show_prefers_a_live_entry_to_a_terminal_one_of_another_collection() {
    let fx = fixture();
    runtime_box(&fx, &[]);
    put_entry(&fx, "aa", "2026-11-12-solo-old", "old solo", "fixed");
    put_entry(&fx, "bb", "2026-11-13-solo", "live solo", "open");

    let out = boxed(&fx, &["show", "solo"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert_eq!(shown.lines().next(), Some("understood: bb/bb"), "{shown}");
}

#[test]
fn a_keyless_show_json_carries_understood_and_the_fields_of_the_scoped_show() {
    let fx = fixture();
    aa_box_with_a_lock_entry(&fx);

    let keyless = boxed(&fx, &["--json", "show", "2026-11-10-lock"]);
    assert_eq!(keyless.status.code(), Some(0), "{}", text(&keyless.stdout));
    let mut value: serde_json::Value = serde_json::from_str(&text(&keyless.stdout)).unwrap();
    let scoped = boxed(&fx, &["--json", "aa/aa", "show", "2026-11-10-lock"]);
    let scoped: serde_json::Value = serde_json::from_str(&text(&scoped.stdout)).unwrap();
    assert_eq!(value["understood"], "aa/aa", "{value}");
    value.as_object_mut().unwrap().remove("understood");
    assert_eq!(value, scoped);
}

#[test]
fn a_named_ledger_scope_does_not_widen_a_show_to_other_collections() {
    let fx = fixture();
    aa_box_with_a_lock_entry(&fx);

    // `runtime/runtime` is the root ledger, the one scope a keyless show widens from: the named
    // form of it must not widen. `runtime` alone is a box key, so it never widens either; that
    // step only pins that the miss stays a refusal.
    for scope in ["runtime", "runtime/runtime"] {
        let out = boxed(&fx, &[scope, "show", "2026-11-10-lock"]);
        let shown = text(&out.stdout);
        assert_ne!(out.status.code(), Some(0), "{scope}: {shown}");
        assert!(!shown.contains("understood"), "{scope}: {shown}");
    }
}

#[test]
fn a_refused_keyless_show_of_a_widened_entry_still_says_where_it_looked() {
    let fx = fixture();
    aa_box_with_a_lock_entry(&fx);

    let out = boxed(&fx, &["show", "2026-11-10-lock", "--section", "Nope"]);
    let shown = text(&out.stdout);
    assert_ne!(out.status.code(), Some(0), "{shown}");
    assert!(shown.contains("understood: aa/aa"), "{shown}");
    assert!(shown.contains("Nope"), "{shown}");
}

#[test]
fn regression_box_receipt_keeps_a_failing_commit_hook_past_passing_checks() {
    let fx = fixture();
    opt_in(&fx);
    committing_box(&fx);
    let hook = fx.root.join(".git/hooks/pre-commit");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    let mut script = String::from("#!/bin/sh\n");
    for check in 0..10 {
        script.push_str(&format!(
            "printf '%s\\n' 'Unrelated check {check}............................................Passed'\n"
        ));
    }
    script.push_str("printf '%s\\n' 'example check......................................................Failed' '- hook id: example-check' 'example-check: REFUSED — fix reference missing-id-123'\nexit 1\n");
    std::fs::write(&hook, script).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    with_usage_db(&fx);

    let out = boxed(
        &fx,
        &[
            "l",
            "add",
            r#"{"kind":"f","title":"Controlled hook refusal","body":"fixture"}"#,
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(1),
        "{} {}",
        text(&out.stdout),
        text(&out.stderr)
    );
    let output = format!("{} {}", text(&out.stdout), text(&out.stderr));
    assert!(output.contains("Unrelated check 0"), "{output}");
    assert!(output.contains("fix reference missing-id-123"), "{output}");
    let rows = box_rows(&fx);
    let row = rows.last().expect("box result recorded");
    assert_eq!(row.outcome, "error");
    let reason = row.error_msg.as_deref().expect("commit failure reason");
    assert!(reason.contains("fix reference missing-id-123"), "{reason}");
    assert!(!reason.contains("Unrelated check 0"), "{reason}");
}

#[test]
fn regression_box_flush_uses_the_native_codex_root_for_a_batched_write() {
    let fx = fixture();
    opt_in(&fx);
    committing_box_as(&fx, "batched");
    let codex = |args: &[&str]| {
        box_command_with(&fx, &fx.root, None, args, &[])
            .env("CODEX_SESSION_ID", "codex-root-test")
            .env("CODEX_THREAD_ID", "codex-child-test")
            .output()
            .unwrap()
    };
    let before = commit_count(&fx);
    let add = codex(&[
        "l",
        "add",
        r#"{"kind":"f","title":"Codex batched","body":"fixture"}"#,
    ]);
    assert_eq!(
        add.status.code(),
        Some(0),
        "{} {}",
        text(&add.stdout),
        text(&add.stderr)
    );
    assert!(
        !text(&add.stdout).contains("box core:"),
        "{}",
        text(&add.stdout)
    );
    assert_eq!(
        commit_count(&fx),
        before,
        "a Codex-owned batched add must wait for flush"
    );

    // The same unqualified root can also own a Claude batch, with a different hold namespace.
    recorded_write(&fx, "codex-root-test", "bugs", BUG_A, "Claude batch\n", 1);
    let hold = "refs/holds/_codex/codex-root-test";
    git(&fx.root, &["update-ref", hold, "HEAD"]);
    let held = codex(&["flush"]);
    assert_eq!(held.status.code(), Some(0), "{}", text(&held.stdout));
    assert!(
        text(&held.stdout).contains("the hold of session codex:"),
        "{}",
        text(&held.stdout)
    );
    assert_eq!(commit_count(&fx), before);
    git(&fx.root, &["update-ref", "-d", hold]);

    let flush = codex(&["flush", "--session", "codex-root-test"]);
    let shown = text(&flush.stdout);
    assert_eq!(
        flush.status.code(),
        Some(0),
        "{shown} {}",
        text(&flush.stderr)
    );
    assert!(shown.contains("committed 1 entries"), "{shown}");
    assert_eq!(commit_count(&fx), before + 1);
    assert_eq!(
        git(&fx.root, &["status", "--porcelain", "--", "docs/boxes/l"]),
        ""
    );
    assert!(session_records(&fx, "codex-root-test").is_some());
    assert_ne!(git(&fx.root, &["status", "--porcelain", "--", BUG_A]), "");
    let again = codex(&["flush"]);
    assert_eq!(again.status.code(), Some(0), "{}", text(&again.stdout));
    assert_eq!(text(&again.stdout), "nothing to commit\n");
}

#[test]
fn regression_box_flush_refuses_ambiguous_native_roots() {
    let fx = flush_fixture();
    let out = box_command_with(&fx, &fx.root, Some("same-root"), &["flush"], &[])
        .env("CODEX_SESSION_ID", "same-root")
        .output()
        .unwrap();
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(shown.contains("unambiguous root session"), "{shown}");
}

#[test]
fn runtime_find_searches_only_runtime() {
    let fx = fixture();
    opt_in(&fx);
    aa_box_with_a_lock_entry(&fx);

    let out = boxed(&fx, &["runtime", "find", "lock"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(shown.contains("  Lock wait\n"), "{shown}");
    assert!(
        !shown.contains("elsewhere"),
        "only the ledger is searched: {shown}"
    );
    assert!(
        shown.contains("live entries of runtime hold \"lock\""),
        "{shown}"
    );
}

#[test]
fn keyless_find_meaning_searches_every_box_and_says_when_no_index_answered() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[]);
    let out = boxed(&fx, &["find", "--meaning", "lock wait"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    // No embedder here, so the entries are ranked by their words and a note says that no index
    // answered.
    assert!(
        shown.contains(
            "note: the semantic query \"lock wait\" did not run, so no semantic index answered"
        ),
        "{shown}"
    );
    assert!(
        shown.contains("ranked for \"lock wait\" (BM25 + KG fallback over 1 box"),
        "{shown}"
    );
}

// Key-less `find` searches every live box and never reads the root ledger: a repository with boxes
// and no `runtime` can search them.
#[test]
fn keyless_find_searches_the_boxes_of_a_repository_with_no_root_ledger() {
    let fx = repo_fixture();
    write_ledger(&fx, "a");
    std::fs::write(
        fx.root.join("docs/boxes/a/a/2026-11-10-lock.md"),
        "---\nentry_kind: f\ntitle: lock wait\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n---\n",
    )
    .unwrap();
    let out = boxed(&fx, &["find", "lock"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(
        shown
            .lines()
            .any(|l| l == "a  2026-11-10-lock  open  lock wait"),
        "{shown}"
    );
    let out = boxed(&fx, &["find", "--meaning", "lock"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    // The key-less meaning search needs no root ledger either: with no index to answer, the
    // entries are ranked by their words and a note says so.
    assert!(
        shown
            .lines()
            .any(|l| l == "a  2026-11-10-lock  open  lock wait"),
        "{shown}"
    );
    assert!(shown.contains("no semantic index answered"), "{shown}");
}

#[test]
fn new_refuses_a_reserved_word_as_key() {
    let fx = repo_fixture();
    let out = boxed(&fx, &["new", "worklog", "list/list", "--title", "X"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with("NOT DONE — the box name \"list\" is reserved"),
        "{shown}"
    );
    assert_eq!(shown.lines().count(), 1, "{shown}");
    assert!(!fx.root.join("docs/boxes").exists(), "nothing written");
}

#[test]
fn the_usage_row_key_is_null_for_the_keyless_form() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[]);
    with_usage_db(&fx);
    let body = body_file(&fx, "b\n");
    let add = |title: &str| {
        vec![
            "add".to_string(),
            "--title".into(),
            title.into(),
            "--kind".into(),
            "note".into(),
            "--text".into(),
            "body".into(),
            body.clone(),
        ]
    };
    let words = add("Keyless");
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let out = boxed(&fx, &words);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let rows = box_rows(&fx);
    let last = rows.last().expect("a row");
    assert_eq!(last.input["key"], serde_json::Value::Null, "{last:?}");
    assert_eq!(last.input["verb"], "add", "{last:?}");
    let words = [vec!["runtime".to_string()], add("Keyed")].concat();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let out = boxed(&fx, &words);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let rows = box_rows(&fx);
    let last = rows.last().expect("a row");
    assert_eq!(last.input["key"], "runtime", "{last:?}");
    assert_eq!(last.input["verb"], "add", "{last:?}");
}

// ---- fix round 1: the runtime alias, core-name boxes, and the clap boundary ----------------------

/// The ledger `key` (the fixture readme [`LEDGER`]) written into the fixture project, uncommitted.
fn write_ledger(fx: &Fixture, key: &str) {
    let dir = fx.root.join(format!("docs/boxes/{key}/{key}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("readme.md"), LEDGER).unwrap();
}

// mutation: drop the live-collection filter of `names::script`/`names::verbs` for `runtime`; the
// alias then runs `frictions.py` and lists it.
#[test]
fn the_runtime_alias_never_runs_a_root_script_that_a_box_key_names() {
    let fx = fixture();
    opt_in(&fx);
    write_ledger(&fx, "frictions");
    runtime_box(
        &fx,
        &[(
            "frictions",
            "\"\"\"Runs as frictions.\"\"\"\nprint('the script ran')\n",
        )],
    );
    let out = boxed(&fx, &["runtime", "frictions"]);
    let stdout = text(&out.stdout);
    assert!(!stdout.contains("the script ran"), "{stdout}");
    assert_eq!(out.status.code(), Some(2), "{stdout}{}", text(&out.stderr));
    assert!(stdout.starts_with("NOT DONE — "), "{stdout}");
    let out = boxed(&fx, &["runtime"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(!stdout.contains("Runs as frictions."), "{stdout}");
    // The key-less word is the box, as before.
    let out = boxed(&fx, &["frictions"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(!stdout.contains("the script ran"), "{stdout}");
}

// mutation: let `as_root_verb` test the key with a strict `load_collection`; a key held by two live
// folders (an ambiguous load) then runs `k.py`, while `check` says that script never runs.
#[test]
fn a_live_box_key_that_fails_a_strict_load_still_wins_over_a_root_script_of_its_name() {
    let fx = fixture();
    identity_repo(&fx);
    write_ledger(&fx, "a");
    // Two collections `k` in two boxes, and no box `k`: the bare name names two collections.
    for b in ["a", "z"] {
        let dir = fx.root.join(format!("docs/boxes/{b}/k"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("readme.md"), LEDGER).unwrap();
    }
    let scripts = fx.root.join("docs/boxes/scripts");
    std::fs::create_dir_all(&scripts).unwrap();
    std::fs::write(scripts.join("k.py"), "print('the script ran')\n").unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "first"]);
    let out = boxed(&fx, &["k"]);
    let stdout = text(&out.stdout);
    assert!(
        !stdout.contains("the script ran"),
        "{stdout}{}",
        text(&out.stderr)
    );
    assert!(!text(&out.stderr).contains("the script ran"));
    assert_eq!(out.status.code(), Some(2), "{stdout}{}", text(&out.stderr));
    assert!(stdout.starts_with("NOT SHOWN — "), "{stdout}");
    assert!(stdout.contains("a/k, z/k"), "{stdout}");
}

// mutation: drop the core-name collision check of `root::refusal`; `box list` then lists the root
// ledger, and with no ledger it names `codescout box new runtime`.
#[test]
fn a_box_named_like_a_core_verb_refuses_the_keyless_verb_in_one_line() {
    let fx = fixture();
    opt_in(&fx);
    write_ledger(&fx, "list");
    write_ledger(&fx, "show");
    write_ledger(&fx, "add");
    runtime_box(&fx, &[]);
    with_usage_db(&fx);
    let before = docs_files(&fx);
    let body = body_file(&fx, "b\n");
    for (word, words) in [
        ("list", vec!["list"]),
        ("show", vec!["show", "x"]),
        (
            "add",
            vec![
                "add", "--title", "T", "--kind", "note", "--text", "body", &body,
            ],
        ),
    ] {
        let out = boxed(&fx, &words);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{words:?}: {shown}");
        assert_eq!(
            shown,
            format!(
                "NOT DONE — \"{word}\" is a core verb and also the key of a box; rename the box (a core verb name is reserved), or use codescout box runtime/runtime {word}\n"
            ),
            "{words:?}"
        );
        let rows = box_rows(&fx);
        let row = rows.last().expect("a row");
        assert_eq!(row.outcome, "error", "{row:?}");
        assert_eq!(
            row.error_msg.as_deref(),
            Some(
                format!(
                    "exit code 2: {}",
                    shown.trim_start_matches("NOT DONE — ").trim_end()
                )
                .as_str()
            ),
            "{row:?}"
        );
    }
    assert_eq!(docs_files(&fx), before, "nothing written");
    // With no root ledger the collision is what the line names, not the missing ledger.
    std::fs::remove_dir_all(fx.root.join("docs/boxes/runtime/runtime")).unwrap();
    let out = boxed(&fx, &["list"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(
        shown.starts_with("NOT DONE — \"list\" is a core verb and also the key of a box;"),
        "{shown}"
    );
}

// The remedy the collision refusal names: `codescout box runtime list` lists the ledger even when a
// live box is named `list`.
#[test]
fn runtime_list_lists_the_ledger_when_a_box_is_named_list() {
    let fx = fixture();
    opt_in(&fx);
    write_ledger(&fx, "list");
    runtime_box(&fx, &[]);
    let body = body_file(&fx, "b\n");
    let out = boxed(
        &fx,
        &[
            "runtime",
            "add",
            "--title",
            "In the ledger",
            "--kind",
            "note",
            "--text",
            "body",
            &body,
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let out = boxed(&fx, &["runtime", "list"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(
        shown.lines().any(|l| l.ends_with("  open  In the ledger")),
        "{shown}"
    );
    assert!(shown.contains("1 live of 1 entries"), "{shown}");
}

// The key-less form: clap fills the key slot with the verb, so the verb's first argument sits in
// the verb slot, and a flag of `box` (`--project`, `--help`, `--json`) that follows it is taken by
// `box`. `--project D` after the arguments of a verb, keyed or key-less, names the repository when
// D is a directory: the call is read as if the flag had come before the key.
#[test]
fn keyless_flags_after_the_first_argument_are_taken_by_box() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(
        &fx,
        &[("hello", "\"\"\"Say hi.\"\"\"\nprint('the script ran')\n")],
    );
    let root = fx.root.to_str().unwrap();
    // The keyed form: the flag after the JSON names the repository, and the entry is filed.
    let out = boxed(
        &fx,
        &[
            "runtime",
            "add",
            r#"{"title":"T0","kind":"note","body":"b\n"}"#,
            "--project",
            root,
        ],
    );
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert_eq!(runtime_entries(&fx).len(), 1, "the entry is filed");
    let out = boxed_at(
        &fx,
        fx.state.path(),
        None,
        &[
            "add",
            r#"{"title":"T","kind":"note","body":"b\n"}"#,
            "--project",
            root,
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    assert_eq!(runtime_entries(&fx).len(), 2);
    // A key-less root script: `--help` after its first argument prints its help, and it does not run.
    let out = boxed(&fx, &["hello", "x", "--help"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert_eq!(stdout, "Say hi.\n");
}

// A root verb is a script that parses its own flags: a flag that `box` does not know reaches it, so
// the script says what it does not take, and the call costs the agent no extra step (adr
// 2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it).
#[test]
fn a_root_verb_sees_a_flag_that_box_does_not_know() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(
        &fx,
        &[(
            "hello",
            "\"\"\"Say hi.\"\"\"\nimport sys\nprint('args', sys.argv[1:])\n",
        )],
    );
    let out = boxed(&fx, &["hello", "--foo", "x"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert!(stdout.contains("args ['--foo', 'x']"), "{stdout}");
}

// The root `check` reports the ledger's findings, then the four root findings and the box
// candidates. `codescout box runtime check` keeps the ledger's own findings only.
#[test]
fn root_check_reports_findings_and_candidates() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[("frictions", "print('f')\n")]);
    let ledger = fx.root.join("docs/boxes/runtime/runtime");
    let entry = |name: &str, extra: &str| {
        std::fs::write(
            ledger.join(format!("2026-11-10-{name}.md")),
            format!("---\nentry_kind: note\ntitle: t\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n{extra}---\n"),
        )
        .unwrap();
    };
    entry("bare", "");
    for i in 1..=5 {
        entry(&format!("g{i}"), "topics: [gate]\n");
    }
    // A folder of scripts at the root ledger's address, a root script a box shadows, and a live
    // collection that a reserved word names. A folder of another collection of the box `runtime`
    // is no finding.
    let boxes = fx.root.join("docs/boxes");
    std::fs::create_dir_all(boxes.join("runtime/runtime/scripts")).unwrap();
    std::fs::write(boxes.join("runtime/runtime/scripts/x.py"), "print('x')\n").unwrap();
    std::fs::create_dir_all(boxes.join("runtime/residuals/scripts")).unwrap();
    std::fs::write(boxes.join("runtime/residuals/scripts/y.py"), "print('y')\n").unwrap();
    // The box `frictions` hides the root script `frictions.py`; `box new` refuses that name, so the
    // box is written by hand.
    let frictions = fx.root.join("docs/boxes/frictions");
    std::fs::create_dir_all(frictions.join("frictions")).unwrap();
    std::fs::write(
        frictions.join("readme.md"),
        "---\nkind: box\ntitle: Frictions\n---\n",
    )
    .unwrap();
    std::fs::write(
        frictions.join("frictions/readme.md"),
        "---\nkind: collection\ntitle: F\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\n",
    )
    .unwrap();
    let list = fx.root.join("docs/boxes/list/list");
    std::fs::create_dir_all(&list).unwrap();
    std::fs::write(
        list.join("readme.md"),
        "---\ntitle: L\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\n",
    )
    .unwrap();
    // `help` is in `RESERVED_KEYS`, not a core verb: the binary answers `codescout box help`
    // before it looks for a box, so a box made by a raw `doc create` under that key is unreachable.
    let help = fx.root.join("docs/boxes/help/help");
    std::fs::create_dir_all(&help).unwrap();
    std::fs::write(
        help.join("readme.md"),
        "---\ntitle: H\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\n",
    )
    .unwrap();

    let out = boxed(&fx, &["check", "--json"]);
    let stdout = text(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(1),
        "{stdout}\n{}",
        text(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_str(&stdout).expect(&stdout);
    assert_eq!(v["no_topic"], serde_json::json!(["2026-11-10-bare"]), "{v}");
    let problems: Vec<&str> = v["root_problems"]
        .as_array()
        .expect(&stdout)
        .iter()
        .map(|p| p.as_str().unwrap())
        .collect();
    assert_eq!(problems.len(), 4, "{v}");
    for needle in [
        "docs/boxes/runtime/runtime/scripts/",
        "docs/boxes/scripts/frictions.py",
        "the box list",
        "the box help is unreachable",
    ] {
        assert!(
            problems.iter().any(|p| p.contains(needle)),
            "{needle:?} in {problems:?}"
        );
    }
    let candidates = v["candidates"].as_array().expect(&stdout);
    assert_eq!(candidates.len(), 1, "{v}");
    assert_eq!(candidates[0]["topic"], "gate");
    assert_eq!(candidates[0]["open"], 5);
    assert_eq!(candidates[0]["entries"].as_array().unwrap().len(), 5);
    assert_eq!(v["findings"]["problems"], serde_json::json!([]), "{v}");
    // `shown` and `box_check` stand once, at the top: the ledger's object carries neither.
    assert_eq!(v["shown"], true, "{v}");
    assert!(v["findings"].get("shown").is_none(), "{v}");
    assert!(v["findings"].get("box_check").is_none(), "{v}");
    assert_eq!(
        v["box_check"],
        serde_json::json!({"code": null, "ran": false}),
        "{v}"
    );
    // The scope names what the root check read.
    let scope = v["scope"].as_str().expect(&stdout);
    for needle in [
        "docs/boxes/runtime/runtime",
        "docs/boxes/scripts/",
        "live collections",
    ] {
        assert!(scope.contains(needle), "{needle:?} in {scope}");
    }

    // The text report names them too, scope line first.
    let out = boxed(&fx, &["check"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{shown}");
    assert!(shown.starts_with("check: runtime/runtime ("), "{shown}");
    assert!(
        shown
            .lines()
            .next()
            .unwrap()
            .contains("docs/boxes/scripts/"),
        "{shown}"
    );
    for needle in [
        "entries with no topic (1)",
        "root problems (4)",
        "box candidates (1):\n- gate: 5 open entries",
    ] {
        assert!(shown.contains(needle), "{needle:?} in\n{shown}");
    }

    // The keyed form reports the ledger's own findings only: here there are none.
    let out = boxed(&fx, &["runtime", "check"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(shown.contains("no findings."), "{shown}");
    assert!(!shown.contains("candidates"), "{shown}");
}

// A repository that still has an old folder of the box system gets one finding per folder, each with
// its move command, and `check` exits 1. A pending record in the old state folder adds the order to
// flush after the move.
#[test]
fn root_check_names_the_move_of_an_old_folder() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[]);
    let out = boxed(&fx, &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    for folder in ["scripts", "templates", "state/batched"] {
        std::fs::create_dir_all(fx.root.join(".codescout").join(folder)).unwrap();
    }
    std::fs::write(fx.root.join(".codescout/state/batched/s1.jsonl"), "{}\n").unwrap();

    let out = boxed(&fx, &["check", "--json"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    let v: serde_json::Value = serde_json::from_str(&stdout).expect(&stdout);
    let problems: Vec<&str> = v["root_problems"]
        .as_array()
        .expect(&stdout)
        .iter()
        .map(|p| p.as_str().unwrap())
        .collect();
    assert_eq!(
        problems,
        [
            ".codescout/scripts is the old place of .codescout/box/scripts; move it from the repository root: mkdir -p .codescout/box && mv .codescout/scripts .codescout/box/scripts; then run codescout box migrate",
            ".codescout/templates is the old place of .codescout/box/templates; move it from the repository root: mkdir -p .codescout/box && mv .codescout/templates .codescout/box/templates",
            ".codescout/state is the old place of .codescout/box/state; move it from the repository root: mkdir -p .codescout/box && mv .codescout/state .codescout/box/state; it holds pending records: run codescout box flush after the move",
        ]
    );

    // After the moves the check is clean again.
    std::fs::create_dir_all(fx.root.join(".codescout/box")).unwrap();
    for folder in ["scripts", "templates", "state"] {
        std::fs::rename(
            fx.root.join(".codescout").join(folder),
            fx.root.join(".codescout/box").join(folder),
        )
        .unwrap();
    }
    let out = boxed(&fx, &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
}

// An old folder that holds only ignored cache files (what a merge or a checkout leaves of the
// scripts it removes) is removed whole, beside a new folder or alone; one real file keeps the
// sentences of the move. A link at an old path is removed with `rm`, never `rm -rf`.
#[test]
fn root_check_says_to_remove_an_old_folder_of_cache_files_and_a_link() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[]);
    let root_problems = |fx: &Fixture| -> Vec<String> {
        let out = boxed(fx, &["check", "--json"]);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{stdout}");
        let v: serde_json::Value = serde_json::from_str(&stdout).expect(&stdout);
        v["root_problems"]
            .as_array()
            .expect(&stdout)
            .iter()
            .map(|p| p.as_str().unwrap().to_string())
            .collect()
    };
    let cache = fx
        .root
        .join(".codescout/scripts/frictions/__pycache__/find.cpython-312.pyc");
    std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
    std::fs::write(&cache, "x").unwrap();
    // Alone, and beside a real new folder: the same sentence.
    assert_eq!(
        root_problems(&fx),
        [".codescout/scripts holds only cache files; remove it from the repository root: rm -rf .codescout/scripts"]
    );
    std::fs::create_dir_all(fx.root.join(".codescout/box/scripts/frictions")).unwrap();
    assert_eq!(
        root_problems(&fx),
        [".codescout/scripts holds only cache files; remove it from the repository root: rm -rf .codescout/scripts"]
    );
    // One real file beside the cache keeps the merge by hand.
    std::fs::write(fx.root.join(".codescout/scripts/frictions/old.py"), "x\n").unwrap();
    assert_eq!(
        root_problems(&fx),
        [".codescout/scripts and .codescout/box/scripts both exist; merge them by hand; then run codescout box migrate"]
    );
    // The remedy of the cache-only sentence leaves the check clean.
    std::fs::remove_dir_all(fx.root.join(".codescout/scripts")).unwrap();
    let out = boxed(&fx, &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    // A link at an old path: `rm`, with no `-rf` and no trailing slash.
    std::os::unix::fs::symlink("box/scripts", fx.root.join(".codescout/scripts")).unwrap();
    assert_eq!(
        root_problems(&fx),
        [".codescout/scripts is a link; remove it from the repository root: rm .codescout/scripts"]
    );
}

// A repository with no root ledger gets the refusal of `check` as it was, with one line more for
// each old folder of the box system; with no old folder the refusal is unchanged.
#[test]
fn root_check_without_a_ledger_still_names_an_old_folder() {
    let fx = repo_fixture();
    let out = boxed(&fx, &["check"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert_eq!(
        shown,
        "NOT DONE — this repository has no root ledger; make it with: codescout box new runtime --title Runtime\n"
    );
    std::fs::create_dir_all(fx.root.join(".codescout/scripts")).unwrap();
    std::fs::write(fx.root.join(".codescout/scripts/a.py"), "x\n").unwrap();
    std::fs::create_dir_all(fx.root.join(".codescout/state")).unwrap();
    let out = boxed(&fx, &["check"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert_eq!(
        shown,
        "NOT DONE — this repository has no root ledger; make it with: codescout box new runtime --title Runtime\n\
         .codescout/scripts is the old place of .codescout/box/scripts; move it from the repository root: mkdir -p .codescout/box && mv .codescout/scripts .codescout/box/scripts; then run codescout box migrate\n\
         .codescout/state is the old place of .codescout/box/state; move it from the repository root: mkdir -p .codescout/box && mv .codescout/state .codescout/box/state\n"
    );
    // Another key-less call keeps its refusal as it was.
    let out = boxed(&fx, &["list"]);
    assert_eq!(
        text(&out.stdout),
        "NOT DONE — this repository has no root ledger; make it with: codescout box new runtime --title Runtime\n"
    );
}

// The refusals of a verb and of a template name the old folder when it exists; otherwise they are
// as they were, byte for byte.
#[test]
fn a_refusal_of_a_verb_or_a_template_points_at_the_old_folder() {
    let fx = fixture();
    box_with_verb(&fx, "file", "print('RAN file')\n");
    let no_verb = "NOT DONE — box l/l has no verb \"nope\"; its verbs: file; core verbs: add, check, close, decisions, edit, end, find, graph, help, list, now, promote, reaffirm, show, supersede, timeline\n";
    let no_template =
        "NOT DONE — no template named \"nope\"; the templates are: adr, constitution, issues, laws, memory, residuals, rulings, runtime, scratch, worklog\n";
    let verb = |fx: &Fixture| text(&boxed(fx, &["l", "nope"]).stdout);
    let template = |fx: &Fixture| text(&boxed(fx, &["new", "nope", "k", "--title", "T"]).stdout);
    assert_eq!(verb(&fx), no_verb);
    assert_eq!(template(&fx), no_template);
    // An old templates folder changes the template refusal only.
    std::fs::create_dir_all(fx.root.join(".codescout/templates")).unwrap();
    assert_eq!(verb(&fx), no_verb);
    assert_eq!(
        template(&fx),
        format!(
            "{}; .codescout/templates is the old place of .codescout/box/templates: run codescout box check\n",
            no_template.trim_end()
        )
    );
    // An old scripts folder changes neither refusal: the gate of the old verb place reads
    // `.codescout/box/scripts`, and `box check` names `.codescout/scripts`.
    std::fs::remove_dir_all(fx.root.join(".codescout/templates")).unwrap();
    std::fs::create_dir_all(fx.root.join(".codescout/scripts")).unwrap();
    assert_eq!(template(&fx), no_template);
    assert_eq!(verb(&fx), no_verb);
}

// The root view has one line for the old folders that exist, and none when there is none.
#[test]
fn the_root_view_names_the_old_folders() {
    let fx = fixture();
    let shown = text(&boxed(&fx, &[]).stdout);
    assert!(!shown.contains("old folders"), "{shown}");
    std::fs::create_dir_all(fx.root.join(".codescout/scripts")).unwrap();
    std::fs::create_dir_all(fx.root.join(".codescout/state")).unwrap();
    let shown = text(&boxed(&fx, &[]).stdout);
    assert_eq!(
        shown
            .lines()
            .filter(|l| l.starts_with("old folders"))
            .collect::<Vec<_>>(),
        ["old folders: .codescout/scripts, .codescout/state; codescout box check names the move"],
        "{shown}"
    );
}

// The JSON root view names the old folders in `old_folders`, as the text view does: an array that is
// empty when there is none, like `missing_boxes`.
// mutation: drop the `old_folders` key from `root_json`.
#[test]
fn the_root_json_lists_the_old_folders() {
    let fx = fixture();
    let old_folders = |fx: &Fixture| -> serde_json::Value {
        let out = boxed(fx, &["--json"]);
        let stdout = text(&out.stdout);
        let v: serde_json::Value = serde_json::from_str(&stdout).expect(&stdout);
        v["old_folders"].clone()
    };
    assert_eq!(old_folders(&fx), serde_json::json!([]));
    std::fs::create_dir_all(fx.root.join(".codescout/scripts")).unwrap();
    std::fs::create_dir_all(fx.root.join(".codescout/state")).unwrap();
    assert_eq!(
        old_folders(&fx),
        serde_json::json!([".codescout/scripts", ".codescout/state"])
    );
}

// The scope line of the root `check` names the three old folders it looks for, so a reader who
// sees no finding knows which paths were examined.
// mutation: write `the old folders of the box system` without the three paths.
#[test]
fn root_check_scope_names_the_old_folders() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[]);
    let shown = text(&boxed(&fx, &["check"]).stdout);
    assert!(
        shown.contains(
            "the old folders of the box system (.codescout/scripts, .codescout/templates, .codescout/state)"
        ),
        "{shown}"
    );
}

// Candidates are a report, not a finding: a ledger whose only news is a candidate checks exit 0.
#[test]
fn root_check_with_candidates_only_exits_0() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[]);
    let ledger = fx.root.join("docs/boxes/runtime/runtime");
    for i in 1..=5 {
        std::fs::write(
            ledger.join(format!("2026-11-10-g{i}.md")),
            "---\nentry_kind: note\ntitle: t\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-11-10\ntopics: [gate]\n---\n",
        )
        .unwrap();
    }
    let out = boxed(&fx, &["check"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(shown.contains("no findings.\n"), "{shown}");
    assert!(
        shown.contains("box candidates (1):\n- gate: 5 open entries"),
        "{shown}"
    );
}

// ---- box writes from a linked worktree (E6a-R7) ------------------------------------------------

/// A repository that has opted in to the derived index (a committed root `.gitignore` with the
/// catalog's ignore line) with the box `l` (`commit` is its `commit:` line, or empty) and the entry
/// "Retries end late", all committed, and its linked worktree `wt` made by `git worktree add`.
/// Returns the fixture and the worktree.
fn opted_in_worktree(commit: &str) -> (Fixture, std::path::PathBuf) {
    worktree_of_box_repo(commit, "/.codescout/derived.db*\n.codescout/\n")
}

/// [`opted_in_worktree`] with the committed root `.gitignore` of `gitignore`: a repository that
/// has not opted in when the text lacks the catalog's ignore line.
fn worktree_of_box_repo(commit: &str, gitignore: &str) -> (Fixture, std::path::PathBuf) {
    let fx = repo_fixture();
    for (k, v) in [
        ("user.name", "t"),
        ("user.email", "t@example.com"),
        ("commit.gpgsign", "false"),
    ] {
        git(&fx.root, &["config", k, v]);
    }
    std::fs::write(fx.root.join(".gitignore"), gitignore).unwrap();
    let dir = fx.root.join("docs/boxes/l/l");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("readme.md"),
        format!(
            "---\nkind: collection\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {{open: open, fixed: terminal}}\ninitial_status: open\n{commit}---\nBody.\n"
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("2026-11-05-retries.md"),
        "---\nentry_kind: f\ntitle: Retries end late\nstatus: open\nstatus_since: 2026-11-05\ncreated: 2026-11-05\n---\nThe retry budget runs out.\n",
    )
    .unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "a box"]);
    let wt = fx.state.path().join("wt");
    git(&fx.root, &["worktree", "add", "-q", wt.to_str().unwrap()]);
    (fx, wt)
}

/// The names of the files of the box `l` under `root`, sorted.
fn box_l_files(root: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root.join("docs/boxes/l/l"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

// mutation: refuse every linked worktree before the nested `doc` call; the three writes then
// exit 2.
#[test]
fn box_writes_in_a_linked_worktree_of_an_opted_in_checkout_write_the_worktree_and_list_it_there() {
    let (fx, wt) = opted_in_worktree("");
    let main_before = box_l_files(&fx.root);
    let main_entry = std::fs::read(fx.root.join("docs/boxes/l/l/2026-11-05-retries.md")).unwrap();

    let out = boxed_at(
        &fx,
        &wt,
        None,
        &[
            "l",
            "add",
            r#"{"title": "Born here", "kind": "f", "body": "x\n"}"#,
        ],
    );
    let stdout = text(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "add: {stdout}{}",
        text(&out.stderr)
    );
    let born = stdout.lines().next().unwrap().to_string();
    assert!(wt.join(format!("docs/boxes/l/l/{born}.md")).is_file());

    let out = boxed_at(
        &fx,
        &wt,
        None,
        &["l", "now", "retries", r#"{"text": "measuring"}"#],
    );
    let stdout = text(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "now: {stdout}{}",
        text(&out.stderr)
    );
    let entry = std::fs::read_to_string(wt.join("docs/boxes/l/l/2026-11-05-retries.md")).unwrap();
    assert!(entry.contains("## Now\n\nmeasuring"), "{entry}");

    let out = boxed_at(&fx, &wt, None, &["l", "close", "retries", "fixed"]);
    let stdout = text(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "close: {stdout}{}",
        text(&out.stderr)
    );

    let out = boxed_at(&fx, &wt, None, &["l", "list"]);
    let stdout = text(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "list: {stdout}{}",
        text(&out.stderr)
    );
    assert!(
        stdout.contains(&born),
        "the list in the worktree shows the new entry: {stdout}"
    );

    assert_eq!(
        box_l_files(&fx.root),
        main_before,
        "main's folder is as it was"
    );
    assert_eq!(
        std::fs::read(fx.root.join("docs/boxes/l/l/2026-11-05-retries.md")).unwrap(),
        main_entry,
        "main's entry is as it was"
    );
}

// mutation: refuse a box that says `commit: batched` in a linked worktree; the add then exits 2.
#[test]
fn a_batched_add_in_a_linked_worktree_of_an_opted_in_checkout_records_there_through_the_binary() {
    let (fx, wt) = opted_in_worktree("commit: batched\n");
    let main_before = box_l_files(&fx.root);
    let (main_head, wt_head) = (
        git(&fx.root, &["rev-parse", "HEAD"]),
        git(&wt, &["rev-parse", "HEAD"]),
    );

    let out = boxed_at(
        &fx,
        &wt,
        Some("sess-w"),
        &[
            "l",
            "add",
            r#"{"title": "Born here", "kind": "f", "body": "x\n"}"#,
        ],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert!(stdout.contains("pending:"), "{stdout}");
    assert_eq!(
        box_l_files(&wt).len(),
        main_before.len() + 1,
        "the entry is a file of the worktree"
    );
    assert_eq!(
        box_l_files(&fx.root),
        main_before,
        "nothing was written in main"
    );
    let records = std::fs::read_to_string(wt.join(".codescout/box/state/batched/sess-w.jsonl"))
        .expect("the worktree's own state folder holds the session's record file");
    assert_eq!(records.lines().count(), 1, "{records}");
    assert!(
        !fx.root.join(".codescout/box/state/batched").exists(),
        "the main checkout holds no record"
    );
    assert_eq!(
        git(&wt, &["rev-parse", "HEAD"]),
        wt_head,
        "nothing is committed in the worktree"
    );
    assert_eq!(
        git(&fx.root, &["rev-parse", "HEAD"]),
        main_head,
        "nothing is committed in main"
    );
}

// mutation: leave the refusal of a linked worktree in `flush::flush_run_at` (the flush then exits 2),
// or run the flush in the main checkout (the commit then lands on main).
#[test]
fn a_batched_add_in_a_linked_worktree_is_flushed_on_the_worktrees_branch_through_the_binary() {
    let (fx, wt) = opted_in_worktree("commit: batched\n");
    let main_before = box_l_files(&fx.root);
    let main_head = git(&fx.root, &["rev-parse", "HEAD"]);
    let add = boxed_at(
        &fx,
        &wt,
        Some("sess-w"),
        &[
            "l",
            "add",
            r#"{"title": "Born here", "kind": "f", "body": "x\n"}"#,
        ],
    );
    assert_eq!(
        add.status.code(),
        Some(0),
        "{}{}",
        text(&add.stdout),
        text(&add.stderr)
    );
    let wt_head = git(&wt, &["rev-parse", "HEAD"]);

    let out = boxed_at(&fx, &wt, Some("sess-w"), &["flush"]);

    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(shown.starts_with("committed 1 entries in l: "), "{shown}");
    assert_eq!(
        git(&wt, &["rev-parse", "HEAD~1"]),
        wt_head,
        "one new commit on the worktree's branch"
    );
    let files = git(&wt, &["show", "--name-only", "--format=", "HEAD"]);
    assert_eq!(files.lines().count(), 1, "{files}");
    assert!(files.starts_with("docs/boxes/l/l/"), "{files}");
    let message = git(&wt, &["log", "-1", "--format=%B"]);
    assert!(
        message.starts_with("docs(trackers): box flush: 1 entries in l"),
        "{message}"
    );
    assert!(
        !wt.join(".codescout/box/state/batched/sess-w.jsonl")
            .exists(),
        "the record is gone"
    );
    assert_eq!(
        git(&fx.root, &["rev-parse", "HEAD"]),
        main_head,
        "main did not move"
    );
    assert_eq!(box_l_files(&fx.root), main_before);
}

/// R5 (E7c-1): a box add in a linked worktree of an opted-in checkout writes the worktree's own
/// file: the entry is a file of the worktree and the main checkout holds nothing new. The one
/// add, through the binary, with no refusal on the way (the listing is the sibling test's).
// mutation: refuse a box write in a linked worktree before the nested `doc` call; the add then
// exits 2 and writes nothing.
#[test]
fn a_box_add_in_a_linked_worktree_of_an_opted_in_checkout_writes_the_worktrees_file() {
    let (fx, wt) = opted_in_worktree("");
    let main_before = box_l_files(&fx.root);
    let wt_before = box_l_files(&wt);

    let out = boxed_at(
        &fx,
        &wt,
        None,
        &[
            "l",
            "add",
            r#"{"title": "Born here", "kind": "f", "body": "x\n"}"#,
        ],
    );

    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let born = stdout.lines().next().unwrap().to_string();
    let file = wt.join(format!("docs/boxes/l/l/{born}.md"));
    assert!(
        file.is_file(),
        "the entry is a file of the worktree: {stdout}"
    );
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("Born here"),
        "the worktree's file holds the entry"
    );
    assert_eq!(box_l_files(&wt).len(), wt_before.len() + 1);
    assert_eq!(
        box_l_files(&fx.root),
        main_before,
        "main's folder is as it was"
    );
    assert!(
        !stdout.contains("NOT DONE"),
        "a refusal prints on stdout, and none was printed: {stdout}"
    );
}

/// R5, R1 (E7c-1): a box write in a linked worktree of a checkout that has not opted in is
/// refused, `add` by the guard of the nested `doc` write and `now`, `edit` and `close` by the read
/// of their entry, with the line to commit, and writes nothing:
/// no file changes in either checkout and no derived index is left. The checkout ignores the
/// index only through `.git/info/exclude`, which is no opt-in.
// mutation: `derived_checkout(ctx)?.or(ctx.current_project.as_deref())` in
// `derived_checkout_for_write` (the opt-in is no longer asked); the add then writes in the
// worktree.
#[test]
fn a_box_write_in_a_linked_worktree_of_a_checkout_that_has_not_opted_in_is_refused_by_the_guard() {
    let (fx, wt) = worktree_of_box_repo("", ".hidden/\n");
    let exclude = fx.root.join(".git/info/exclude");
    std::fs::create_dir_all(exclude.parent().unwrap()).unwrap();
    std::fs::write(&exclude, "/.codescout/derived.db*\n").unwrap();
    let (main_before, wt_before) = (box_l_files(&fx.root), box_l_files(&wt));
    let entry = "docs/boxes/l/l/2026-11-05-retries.md";
    let wt_entry = std::fs::read(wt.join(entry)).unwrap();

    for (verb, args, guard_speaks, says) in [
        (
            "add",
            vec![
                "l",
                "add",
                r#"{"title": "Born here", "kind": "f", "body": "x\n"}"#,
            ],
            true,
            "has not opted in",
        ),
        // `now`, `edit` and `close` read their entry first, and a read of a checkout that has not
        // opted in is refused with the line to commit (`derived_checkout_for_read`): the write
        // guard's text with the verb of a read.
        (
            "now",
            vec!["l", "now", "retries", r#"{"text": "measuring"}"#],
            true,
            "has not opted in",
        ),
        (
            "edit",
            vec!["l", "edit", "retries", "--old", "retries", "--new", "x"],
            true,
            "has not opted in",
        ),
        (
            "close",
            vec!["l", "close", "retries", "fixed"],
            true,
            "has not opted in",
        ),
    ] {
        let out = boxed_at(&fx, &wt, None, &args);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{verb}: {shown}");
        assert!(shown.starts_with("NOT DONE — "), "{verb}: {shown}");
        assert!(
            shown.contains(says),
            "{verb}: the refusal says `{says}`: {shown}"
        );
        if guard_speaks {
            assert!(
                shown.contains("/.codescout/derived.db*"),
                "{verb}: the line to commit: {shown}"
            );
        }
        assert!(
            !shown.contains("linked worktree of the main checkout"),
            "{verb}: no worktree refusal: {shown}"
        );
    }
    assert_eq!(
        box_l_files(&wt),
        wt_before,
        "nothing was written in the worktree"
    );
    assert_eq!(
        box_l_files(&fx.root),
        main_before,
        "nothing was written in main"
    );
    assert_eq!(std::fs::read(wt.join(entry)).unwrap(), wt_entry);
    for root in [&wt, &fx.root] {
        assert!(
            !root.join(".codescout/derived.db").exists(),
            "no derived index is left in {root:?}"
        );
    }
}

// ---- the other four writes from an opted-in linked worktree (E6a final review, I-1) -------------
//
// `box_writes_in_a_linked_worktree_...` above drives `add`, `now` and `close`. `supersede`,
// `reaffirm`, `promote` and `end` each take their own entry point (`write.rs`, `promote.rs`,
// `end.rs`), and their unit tests start below it, so these four run the real binary from the
// worktree.

/// A repository that has opted in to the derived index, with the files `files` (relative path,
/// text) and `src/lib.rs`, all committed, and its linked worktree `wt` made by `git worktree add`.
fn opted_in_worktree_with(files: &[(&str, String)]) -> (Fixture, std::path::PathBuf) {
    worktree_with(files, "/.codescout/derived.db*\n.codescout/\n")
}

/// [`opted_in_worktree_with`] with the committed root `.gitignore` of `gitignore`: a repository
/// that has not opted in when the text lacks the catalog's ignore line.
fn worktree_with(files: &[(&str, String)], gitignore: &str) -> (Fixture, std::path::PathBuf) {
    let fx = repo_fixture();
    for (k, v) in [
        ("user.name", "t"),
        ("user.email", "t@example.com"),
        ("commit.gpgsign", "false"),
    ] {
        git(&fx.root, &["config", k, v]);
    }
    put(&fx, ".gitignore", gitignore);
    put(&fx, "src/lib.rs", LIB_RS);
    for (rel, body) in files {
        put(&fx, rel, body);
    }
    commit_all(&fx);
    let wt = fx.state.path().join("wt");
    git(&fx.root, &["worktree", "add", "-q", wt.to_str().unwrap()]);
    (fx, wt)
}

/// The files under `root` (all of them but `.git`), by relative path, with their bytes.
fn tree_of(root: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn walk(
        base: &std::path::Path,
        dir: &std::path::Path,
        out: &mut std::collections::BTreeMap<String, Vec<u8>>,
    ) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let path = e.path();
            let name = e.file_name();
            if name == ".git" || name == ".codescout" {
                continue;
            }
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                let rel = path
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                out.insert(rel, std::fs::read(&path).unwrap());
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// Runs `args` from the worktree `wt` and asserts it exits 0, that the worktree's files changed and
/// that main's files are as they were; returns the output text.
fn runs_in_the_worktree_only(
    fx: &Fixture,
    wt: &std::path::Path,
    verb: &str,
    args: &[&str],
) -> String {
    let (main_before, wt_before) = (tree_of(&fx.root), tree_of(wt));
    let out = boxed_at(fx, wt, None, args);
    let shown = text(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{verb}: {shown}{}",
        text(&out.stderr)
    );
    assert_ne!(tree_of(wt), wt_before, "{verb} wrote in the worktree");
    assert_eq!(
        tree_of(&fx.root),
        main_before,
        "{verb} wrote nothing in main"
    );
    shown
}

fn decision_boxes_and_entry(anchored: bool) -> Vec<(&'static str, String)> {
    let extra = if anchored {
        anchors_of(LIB_RS, "src/lib.rs#alpha")
    } else {
        String::new()
    };
    vec![
        ("docs/boxes/a/a/readme.md", DECISION_BOX.to_string()),
        ("docs/boxes/b/b/readme.md", DECISION_BOX.to_string()),
        (
            "docs/boxes/a/a/2026-11-01-old-cache.md",
            decision_file("Old cache", "open", "2026-11-01", &extra, "We decided."),
        ),
    ]
}

// mutation: refuse the verb `supersede` in a linked worktree; the supersede then exits 2.
#[test]
fn supersede_in_a_linked_worktree_of_an_opted_in_checkout_writes_both_boxes_in_the_worktree() {
    let (fx, wt) = opted_in_worktree_with(&decision_boxes_and_entry(false));
    let body = body_file(&fx, "It is faster.\n");
    let shown = runs_in_the_worktree_only(
        &fx,
        &wt,
        "supersede",
        &[
            "b",
            "supersede",
            "2026-11-01-old-cache",
            "--title",
            "New cache",
            "--text",
            "body",
            &body,
        ],
    );
    let new = shown.lines().next().unwrap();
    assert!(
        wt.join(format!("docs/boxes/b/b/{new}.md")).is_file(),
        "the successor is in the worktree's box b: {shown}"
    );
    let old = std::fs::read_to_string(wt.join("docs/boxes/a/a/2026-11-01-old-cache.md")).unwrap();
    assert!(old.contains("status: superseded"), "{old}");
}

// mutation: as above for the verb `reaffirm`.
#[test]
fn reaffirm_in_a_linked_worktree_of_an_opted_in_checkout_writes_the_worktree() {
    let (fx, wt) = opted_in_worktree_with(&decision_boxes_and_entry(true));
    let body = body_file(&fx, "alpha still returns a number.\n");
    runs_in_the_worktree_only(
        &fx,
        &wt,
        "reaffirm",
        &[
            "a",
            "reaffirm",
            "2026-11-01-old-cache",
            "--text",
            "reason",
            &body,
        ],
    );
    let entry = std::fs::read_to_string(wt.join("docs/boxes/a/a/2026-11-01-old-cache.md")).unwrap();
    assert!(entry.contains("alpha still returns a number."), "{entry}");
}

// mutation: as above for the verb `promote`.
#[test]
fn promote_in_a_linked_worktree_of_an_opted_in_checkout_writes_both_boxes_in_the_worktree() {
    let note = "---\nentry_kind: note\ntitle: Cache rule\nstatus: open\nstatus_since: 2026-11-05\ncreated: 2026-11-05\n---\nCache everything.\n";
    let boxes = |key: &str, readme: &str| {
        (
            format!("docs/boxes/{key}/{key}/readme.md"),
            readme.replace("commit: new-entries\n", ""),
        )
    };
    let (n, l) = (boxes("notes", NOTES), boxes("lessons", LESSONS));
    let files = [
        (n.0.as_str(), n.1.clone()),
        (l.0.as_str(), l.1.clone()),
        (
            "docs/boxes/notes/notes/2026-11-05-cache-rule.md",
            note.to_string(),
        ),
    ];
    let (fx, wt) = opted_in_worktree_with(&files);
    let shown = runs_in_the_worktree_only(
        &fx,
        &wt,
        "promote",
        &[
            "notes",
            "promote",
            "2026-11-05-cache-rule",
            "--to",
            "lessons",
            "--title",
            "Cache lesson",
        ],
    );
    let born = shown.lines().next().unwrap();
    assert!(
        wt.join(format!("docs/boxes/lessons/lessons/{born}.md"))
            .is_file(),
        "the lesson is in the worktree's box: {shown}"
    );
    let source =
        std::fs::read_to_string(wt.join("docs/boxes/notes/notes/2026-11-05-cache-rule.md"))
            .unwrap();
    assert!(source.contains("status: promoted"), "{source}");
}

// mutation: as above for the verb `end`.
#[test]
fn end_in_a_linked_worktree_of_an_opted_in_checkout_writes_ended_in_the_worktree() {
    let files = [
        ("docs/boxes/work/work/readme.md", WORK_STREAM.to_string()),
        (
            "docs/boxes/work/work/2026-11-17-a-task.md",
            stream_entry("done"),
        ),
    ];
    let (fx, wt) = opted_in_worktree_with(&files);
    runs_in_the_worktree_only(&fx, &wt, "end", &["work", "end"]);
    let ended = |root: &std::path::Path| {
        std::fs::read_to_string(root.join("docs/boxes/work/work/readme.md"))
            .unwrap()
            .lines()
            .any(|l| l.starts_with("ended: "))
    };
    assert!(ended(&wt), "the worktree's readme says the stream ended");
    assert!(
        wt.join("docs/boxes/work/work/2026-11-17-a-task.md")
            .is_file(),
        "nothing moved in the worktree"
    );
    assert!(!ended(&fx.root), "main's readme is untouched");
}

// `end` has no `doc` call: it splices the readme through the catalogued write, so the opt-in is
// not asked and a linked worktree of a checkout that has not opted in takes it like any other.
// mutation: refuse `end` in a linked worktree of a checkout that has not opted in; it then exits 2.
#[test]
fn end_in_a_worktree_without_the_opt_in_writes_only_the_worktrees_readme() {
    let files = [
        ("docs/boxes/work/work/readme.md", WORK_STREAM.to_string()),
        (
            "docs/boxes/work/work/2026-11-17-a-task.md",
            stream_entry("done"),
        ),
    ];
    let (fx, wt) = worktree_with(&files, ".hidden/\n");
    let readme = "docs/boxes/work/work/readme.md";
    let (main_before, wt_before) = (tree_of(&fx.root), tree_of(&wt));

    let out = boxed_at(&fx, &wt, None, &["work", "end"]);
    let shown = text(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "end: {shown}{}",
        text(&out.stderr)
    );

    let after = tree_of(&wt);
    let changed: Vec<&String> = after
        .iter()
        .filter(|(path, bytes)| wt_before.get(*path) != Some(*bytes))
        .map(|(path, _)| path)
        .collect();
    assert_eq!(changed, [readme], "only the worktree's readme changed");
    assert!(
        String::from_utf8_lossy(&after[readme])
            .lines()
            .any(|l| l.starts_with("ended: ")),
        "the worktree's readme says the stream ended"
    );
    assert_eq!(after.len(), wt_before.len(), "no file was added or removed");
    assert_eq!(tree_of(&fx.root), main_before, "main is as it was");
    for root in [&wt, &fx.root] {
        assert!(
            !root.join(".codescout/derived.db").exists(),
            "no derived index is made in {root:?}"
        );
    }
}

// ---- a box of several collections ---------------------------------------------------------------

const BOX_LEDGER: &str = "---\ntitle: Notes\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nThe notes of the box.\n";

/// A readme of a stream that declares `kinds`.
fn box_stream(kinds: &str) -> String {
    format!("---\ntitle: Residuals\nlifetime: stream\nentry_kinds: [{kinds}]\nstatuses: {{open: open, done: terminal}}\ninitial_status: open\nexit_when: it ships\n---\nThe residuals.\n")
}

/// The box `runtime` with the summary `The root ledger.` and the collections `files`
/// (`(collection, readme)`), in a real repository with everything committed.
fn runtime_of(fx: &Fixture, files: &[(&str, &str)]) {
    identity_repo(fx);
    let base = fx.root.join("docs/boxes/runtime");
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(
        base.join("readme.md"),
        "---\nkind: box\ntitle: Runtime\nsummary: The root ledger.\n---\nThe ledger and its logs.\n",
    )
    .unwrap();
    for (collection, readme) in files {
        std::fs::create_dir_all(base.join(collection)).unwrap();
        std::fs::write(base.join(collection).join("readme.md"), readme).unwrap();
    }
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "boxes"]);
}

/// The entry files (no readme) of the collection folder `rel`.
fn entries_in(fx: &Fixture, rel: &str) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(fx.root.join(rel))
        .unwrap()
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| n != "readme.md")
        .collect();
    out.sort();
    out
}

// mutation: let `add` on a box key file in the first collection, or in the box's bare-name
// collection `runtime/runtime`.
#[test]
fn add_on_a_box_routes_by_kind() {
    let fx = fixture();
    opt_in(&fx);
    runtime_of(
        &fx,
        &[
            ("runtime", BOX_LEDGER),
            ("residuals", &box_stream("residual, measurement")),
        ],
    );
    let body = body_file(&fx, "b\n");
    let out = boxed(
        &fx,
        &[
            "runtime",
            "add",
            "--kind",
            "measurement",
            "--title",
            "t",
            "--text",
            "body",
            &body,
        ],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let filed = entries_in(&fx, "docs/boxes/runtime/residuals");
    assert_eq!(filed.len(), 1, "{filed:?}: {stdout}");
    assert!(
        entries_in(&fx, "docs/boxes/runtime/runtime").is_empty(),
        "{stdout}"
    );
    assert!(
        stdout.contains("note: filed in runtime/residuals, the collection of box runtime that declares the kind measurement"),
        "{stdout}"
    );
}

// mutation: let `route_add` take the first collection that declares the kind.
#[test]
fn add_on_a_box_refuses_a_kind_two_collections_declare() {
    let fx = fixture();
    runtime_of(
        &fx,
        &[
            (
                "runtime",
                &BOX_LEDGER.replace("entry_kinds: [note]", "entry_kinds: [note, residual]"),
            ),
            ("residuals", &box_stream("residual")),
        ],
    );
    let body = body_file(&fx, "b\n");
    let out = boxed(
        &fx,
        &[
            "runtime", "add", "--kind", "residual", "--title", "t", "--text", "body", &body,
        ],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}{}", text(&out.stderr));
    assert!(stdout.starts_with("NOT DONE — "), "{stdout}");
    assert!(
        stdout.contains("codescout box runtime/runtime add")
            && stdout.contains("codescout box runtime/residuals add"),
        "{stdout}"
    );
    assert!(entries_in(&fx, "docs/boxes/runtime/residuals").is_empty());
    assert!(entries_in(&fx, "docs/boxes/runtime/runtime").is_empty());
}

// mutation: resolve a bare name before the box keys in `names::aim`.
#[test]
fn a_box_key_wins_over_a_bare_collection_name() {
    let fx = fixture();
    for (rel, readme) in [
        (
            "docs/boxes/bugs/readme.md",
            "---\nkind: box\ntitle: Bugs\n---\n".to_string(),
        ),
        ("docs/boxes/bugs/bugs/readme.md", LEDGER.to_string()),
        (
            "docs/boxes/quality/readme.md",
            "---\nkind: box\ntitle: Quality\n---\n".to_string(),
        ),
        ("docs/boxes/quality/bugs/readme.md", LEDGER.to_string()),
        ("docs/boxes/quality/flaky/readme.md", LEDGER.to_string()),
    ] {
        let path = fx.root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, readme).unwrap();
    }
    let out = boxed(&fx, &["bugs"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(
        stdout.contains("\nin box bugs (key bugs-bugs)\n"),
        "{stdout}"
    );
    let out = boxed(&fx, &["quality/bugs"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(
        stdout.contains("\nin box quality (key quality-bugs)\n"),
        "{stdout}"
    );
    // The box of several collections opens its own view.
    let out = boxed(&fx, &["quality"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("quality (box): Quality\n"), "{stdout}");
    assert!(stdout.contains("\n  bugs (ledger) 0 hot: L\n"), "{stdout}");
    assert!(stdout.contains("\n  flaky (ledger) 0 hot: L\n"), "{stdout}");
}

// mutation: print a box of several collections as one line per collection, as the old root view did.
#[test]
fn the_root_view_groups_a_box_of_several_collections() {
    let fx = fixture();
    runtime_of(
        &fx,
        &[
            ("runtime", BOX_LEDGER),
            ("residuals", &box_stream("residual")),
        ],
    );
    std::fs::write(
        fx.root.join("docs/boxes/runtime/runtime/2026-11-20-one.md"),
        "---\nentry_kind: note\ntitle: One\nstatus: open\nstatus_since: 2026-11-20\ncreated: 2026-11-20\n---\n",
    )
    .unwrap();
    let out = boxed(&fx, &[]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    let lines: Vec<&str> = stdout.lines().collect();
    let at = lines
        .iter()
        .position(|l| *l == "  runtime (box) 2 collections  The root ledger.")
        .unwrap_or_else(|| panic!("no box line: {stdout}"));
    assert_eq!(lines[at + 1], "    residuals (stream) 0 hot", "{stdout}");
    assert_eq!(lines[at + 2], "    runtime (ledger) 1 hot", "{stdout}");
    // The JSON view names the box and the address of each collection.
    let out = boxed(&fx, &["--json"]);
    let v: serde_json::Value = serde_json::from_str(&text(&out.stdout)).unwrap();
    assert_eq!(
        v["boxes"],
        serde_json::json!([{
            "key": "runtime",
            "title": "Runtime",
            "summary": "The root ledger.",
            "collections": ["runtime/residuals", "runtime/runtime"],
            // Always there: a reader takes an absent key as an older binary, which cannot tell.
            "problem": null,
        }]),
        "{v}"
    );
    let residuals = v["collections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["address"] == "runtime/residuals")
        .unwrap_or_else(|| panic!("{v}"));
    assert_eq!(residuals["box"], "runtime", "{v}");
}

// mutation: print a box of one collection as its bare collection line whatever the box readme says, as
// the root view did: the filing rule of the box and its name are then lost.
#[test]
fn the_root_view_names_a_box_of_one_collection_when_the_box_has_a_summary() {
    let fx = fixture();
    runtime_of(&fx, &[("runtime", BOX_LEDGER)]);
    for (rel, readme) in [
        (
            "docs/boxes/quality/readme.md",
            "---\nkind: box\ntitle: Quality\nsummary: A defect or a gap that someone found.\n---\n",
        ),
        ("docs/boxes/quality/bugs/readme.md", LEDGER),
        (
            "docs/boxes/notes/readme.md",
            "---\nkind: box\ntitle: Notes\n---\n",
        ),
        ("docs/boxes/notes/jots/readme.md", LEDGER),
    ] {
        let path = fx.root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, readme).unwrap();
    }
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "more boxes"]);
    let out = boxed(&fx, &[]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    let lines: Vec<&str> = stdout.lines().collect();
    let at = lines
        .iter()
        .position(|l| *l == "  quality (box) 1 collection  A defect or a gap that someone found.")
        .unwrap_or_else(|| panic!("no box line for a box of one collection: {stdout}"));
    assert_eq!(lines[at + 1], "    bugs (ledger) 0 hot", "{stdout}");
    // A box with no summary has no filing rule to show: its collection stays one line.
    assert!(!stdout.contains("notes (box)"), "{stdout}");
    assert!(stdout.contains("\n  notes/jots (ledger) 0 hot"), "{stdout}");
    // The root ledger is shown by the head, not by the box list.
    assert!(!stdout.contains("runtime (box)"), "{stdout}");
}

// mutation: move the stream's folder, or re-emit the frontmatter of the readme.
#[test]
fn end_writes_ended_and_moves_nothing() {
    let fx = fixture();
    let recon = "---\ntitle:   Recon   # hand formatted\nlifetime: stream\nentry_kinds: [task]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nexit_when: >\n  the plan\n  is done\nstale_after: 14d\n---\nThe recon log.\n";
    runtime_of(&fx, &[("runtime", BOX_LEDGER), ("recon", recon)]);
    std::fs::write(
        fx.root.join("docs/boxes/runtime/recon/2026-11-20-one.md"),
        stream_entry("done"),
    )
    .unwrap();
    let before = docs_files(&fx);
    let root = text(&boxed(&fx, &[]).stdout);
    assert!(root.contains("    recon (stream) 0 hot"), "{root}");
    let out = boxed(&fx, &["runtime/recon", "end"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let today = chrono::Utc::now().date_naive().to_string();
    let readme = "docs/boxes/runtime/recon/readme.md";
    let after = docs_files(&fx);
    // The same files, and every byte the same but the one line after the exit_when value.
    let names = |files: &[(String, Vec<u8>)]| -> Vec<String> {
        files.iter().map(|(p, _)| p.clone()).collect()
    };
    assert_eq!(names(&after), names(&before), "no file moved or was made");
    for ((path, old), (_, new)) in before.iter().zip(&after) {
        if path.ends_with(readme) {
            let expected = recon.replace("  is done\n", &format!("  is done\nended: {today}\n"));
            assert_eq!(String::from_utf8_lossy(new), expected);
        } else {
            assert_eq!(old, new, "{path} changed");
        }
    }
    // The root view no longer lists it; `list --all` still lists its entries.
    let root = text(&boxed(&fx, &[]).stdout);
    assert!(!root.contains("recon"), "{root}");
    let out = boxed(&fx, &["runtime/recon", "list", "--all"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.starts_with("2026-11-20-one  done  "), "{stdout}");
    // `end` on the box of several collections names each.
    let out = boxed(&fx, &["runtime", "end"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(
        stdout.contains("codescout box runtime/recon end")
            && stdout.contains("codescout box runtime/runtime end"),
        "{stdout}"
    );
}

// ---- the skeleton step of the first write ------------------------------------------------------

const SKELETON_MADE: &str =
    "skeleton: made .codescout/harness.md, docs/boxes/runtime/readme.md, docs/boxes/runtime/runtime/readme.md";

/// A first `add` that the root ledger takes.
const FIRST_ADD: [&str; 7] = ["add", "--kind", "note", "--title", "First", "--topics", "t"];

/// The lines of `stdout` that the skeleton step printed.
fn skeleton_lines(stdout: &str) -> Vec<&str> {
    stdout
        .lines()
        .filter(|l| l.starts_with("skeleton:"))
        .collect()
}

/// The entries of the root ledger on disk, sorted.
fn root_entries(root: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root.join("docs/boxes/runtime/runtime"))
        .into_iter()
        .flatten()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".md") && n != "readme.md")
        .collect();
    names.sort();
    names
}

/// The checkout at `root` has no part of a skeleton.
fn assert_no_skeleton(root: &std::path::Path, why: &str) {
    for rel in [".codescout/harness.md", "docs/boxes/runtime"] {
        assert!(!root.join(rel).exists(), "{rel} was made: {why}");
    }
}

/// Give the repository of `fx` its skeleton, the way a first `box new runtime` makes it (the index
/// and the root ledger `runtime`), and commit it, so a later write prints no `skeleton:` line and the
/// checkout stays clean. Needs a real repository (the commit is the staged skeleton and nothing else
/// is staged).
fn with_skeleton(fx: &Fixture) {
    let out = boxed(fx, &["new", "runtime", "--title", "Runtime"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    git(
        &fx.root,
        &["add", "--", ".codescout/harness.md", "docs/boxes/runtime"],
    );
    git(&fx.root, &["commit", "-q", "-m", "the box skeleton"]);
}

/// A real repository with one commit and nothing of codescout: no `.codescout/`, no box. `opted`
/// commits the line of the derived index.
fn fresh_repository(opted: bool) -> Fixture {
    let fx = bare_repo_fixture();
    std::fs::remove_dir_all(fx.root.join(".codescout")).unwrap();
    let ignore = if opted {
        "/.codescout/derived.db*\n"
    } else {
        "target/\n"
    };
    std::fs::write(fx.root.join(".gitignore"), ignore).unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "first"]);
    fx
}

// mutation: call the skeleton step for the bare view again; or take the `changes` baseline in a
// repository with no box (the call of a session then leaves `.codescout/box/seen/`).
#[test]
fn a_bare_call_in_a_fresh_repository_writes_nothing_and_names_the_first_write() {
    for opted in [false, true] {
        let fx = fresh_repository(opted);
        let ignore = std::fs::read(fx.root.join(".gitignore")).unwrap();
        for session in [None, Some("s-bare")] {
            let out = boxed_in(&fx, session, &[]);
            let shown = text(&out.stdout);
            assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
            assert!(
                shown.contains("The root index .codescout/harness.md is missing.\n"),
                "{shown}"
            );
            assert!(
                shown.contains("runtime: none; the first write makes the root ledger: codescout box add --kind note --title \"<title>\" --text body -, or codescout box new <template> <box>/<collection>"),
                "{shown}"
            );
            assert!(skeleton_lines(&shown).is_empty(), "{shown}");

            // The object and exit 2 of a repository with no box are a contract of the readers
            // (`tests/oss_boundary_contracts.rs`); the reason names the first write too.
            let out = boxed_in(&fx, session, &["--json"]);
            let shown = text(&out.stdout);
            assert_eq!(out.status.code(), Some(2), "{shown}");
            let v: serde_json::Value = serde_json::from_str(&shown).unwrap();
            assert_eq!(v["shown"], false, "{v}");
            let why = v["not_shown"].as_str().unwrap();
            assert!(why.starts_with("no boxes in this repository"), "{v}");
            assert!(
                why.contains("codescout box add") && why.contains("codescout box new"),
                "{v}"
            );
        }
        assert!(!fx.root.join(".codescout").exists(), "opted={opted}");
        assert!(!fx.root.join("docs").exists(), "opted={opted}");
        assert_eq!(std::fs::read(fx.root.join(".gitignore")).unwrap(), ignore);
        assert_eq!(git(&fx.root, &["status", "--porcelain", "-uall"]), "");
    }
}

// mutation: drop the `makes_the_ledger` step from `write`; the first `add` is then refused.
#[test]
fn the_first_add_makes_the_skeleton_and_files_the_entry_and_the_second_only_files() {
    let fx = fresh_repository(true);
    let head_before = git(&fx.root, &["rev-parse", "HEAD"]);
    // The body comes from stdin: the checks before the make read it, and the add reads it again.
    let args = [&FIRST_ADD[..], &["--text", "body", "-"]].concat();
    let out = boxed_stdin(&fx, &args, "The body from stdin.\n");
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    let entries = root_entries(&fx.root);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert!(
        shown.contains(entries[0].trim_end_matches(".md")),
        "{shown}"
    );
    let entry = fx.root.join("docs/boxes/runtime/runtime").join(&entries[0]);
    let entry = std::fs::read_to_string(entry).unwrap();
    assert!(entry.contains("The body from stdin."), "{entry}");

    let lines = skeleton_lines(&shown);
    assert_eq!(lines[0], SKELETON_MADE, "{shown}");
    // The lines come after the answer of the add and end the output.
    let all: Vec<&str> = shown.lines().collect();
    assert_eq!(all[all.len() - lines.len()..], lines[..], "{shown}");
    assert_eq!(
        lines[1..],
        [
            "skeleton: added the line .hidden/ to .gitignore: the local files of a box are never committed",
            "skeleton: git add .codescout/harness.md docs/boxes/runtime/readme.md docs/boxes/runtime/runtime/readme.md .gitignore",
            "skeleton: git commit -m \"docs: the box skeleton\" -- .codescout/harness.md docs/boxes/runtime/readme.md docs/boxes/runtime/runtime/readme.md .gitignore",
        ],
        "{shown}"
    );
    assert_eq!(
        std::fs::read_to_string(fx.root.join(".gitignore")).unwrap(),
        "/.codescout/derived.db*\n.hidden/\n"
    );
    // The step commits nothing and stages nothing: the printed lines are the way to commit.
    assert_eq!(git(&fx.root, &["diff", "--cached", "--name-only"]), "");
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head_before);

    let out = boxed(&fx, &["add", "--kind", "note", "--title", "Second"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(skeleton_lines(&shown).is_empty(), "{shown}");
    assert_eq!(root_entries(&fx.root).len(), 2);
    let view = text(&boxed(&fx, &[]).stdout);
    assert!(
        !view.contains("is missing") && !view.contains("runtime: none"),
        "{view}"
    );
}

// mutation: print the lines on stderr under --json, as `pending::attach_lines` does for a write;
// mutation: drop `step.files = made`.
#[test]
fn the_json_of_a_first_write_carries_the_skeleton_lines() {
    for args in [
        &FIRST_ADD[..],
        &["new", "adr", "knowledge/adr", "--title", "ADR"],
    ] {
        let fx = fresh_repository(true);
        let out = boxed(&fx, &[&["--json"], args].concat());
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
        let v: serde_json::Value = serde_json::from_str(&shown).expect("one JSON object");
        assert_eq!(v["done"], true, "{v}");
        assert_eq!(v["skeleton"][0], SKELETON_MADE, "{v}");
        // The files are named as data too: what a script commits, or removes when its commit fails.
        let files = v["skeleton_files"].as_array().expect("the files").iter();
        let files: Vec<&str> = files.map(|f| f.as_str().unwrap()).collect();
        assert_eq!(
            format!("skeleton: made {}", files.join(", ")),
            SKELETON_MADE,
            "{v}"
        );
        let last = v["skeleton"].as_array().unwrap().last().unwrap();
        assert!(
            last.as_str()
                .unwrap()
                .starts_with("skeleton: git commit -m "),
            "{v}"
        );
    }
}

// mutation: drop `after_a_write` from `make_run`; the repository then keeps no root ledger and no
// index (the release gap 2026-11-24).
#[test]
fn the_first_box_new_makes_its_box_and_the_skeleton() {
    let fx = fresh_repository(true);
    let out = boxed(&fx, &["new", "adr", "knowledge/adr", "--title", "ADR"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(
        shown.starts_with("created docs/boxes/knowledge/adr/readme.md from template adr\n"),
        "{shown}"
    );
    assert_eq!(skeleton_lines(&shown)[0], SKELETON_MADE, "{shown}");
    for rel in [
        "docs/boxes/knowledge/adr/readme.md",
        "docs/boxes/runtime/runtime/readme.md",
        ".codescout/harness.md",
    ] {
        assert!(fx.root.join(rel).is_file(), "{rel}: {shown}");
    }
    let out = boxed(&fx, &["new", "issues", "quality/bugs", "--title", "Bugs"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(skeleton_lines(&shown).is_empty(), "{shown}");
}

// mutation: make the skeleton before the make of the call; `new runtime` then finds its own ledger
// and is refused with "exists".
#[test]
fn the_first_box_new_runtime_makes_the_index_and_does_not_meet_its_own_ledger() {
    let fx = fresh_repository(true);
    let out = boxed(&fx, &["new", "runtime", "--title", "My ledger"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert_eq!(
        skeleton_lines(&shown),
        [
            "skeleton: made .codescout/harness.md",
            "skeleton: git add .codescout/harness.md",
            "skeleton: git commit -m \"docs: the box skeleton\" -- .codescout/harness.md",
        ],
        "{shown}"
    );
    let readme =
        std::fs::read_to_string(fx.root.join("docs/boxes/runtime/runtime/readme.md")).unwrap();
    assert!(readme.contains("title: My ledger"), "{readme}");
}

// mutation: drop both the `index_missing` check and `create_new` of `make_index`; an existing
// index, of any bytes, is then overwritten. Each guard masks the other, so a single one is covered
// by the unit test `make_index_leaves_an_existing_file_of_any_bytes_alone`.
#[test]
fn an_existing_skeleton_index_is_never_touched() {
    for bytes in ["mine\n", ""] {
        let fx = repo_fixture();
        opt_in(&fx);
        let index = fx.root.join(".codescout/harness.md");
        std::fs::write(&index, bytes).unwrap();
        // A box that is there does not stand in for the root ledger.
        let dir = fx.root.join("docs/boxes/l/l");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("readme.md"), LEDGER).unwrap();
        let out = boxed(&fx, &FIRST_ADD);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
        assert_eq!(std::fs::read_to_string(&index).unwrap(), bytes, "{shown}");
        let lines = skeleton_lines(&shown);
        assert_eq!(
            lines[0],
            "skeleton: made docs/boxes/runtime/readme.md, docs/boxes/runtime/runtime/readme.md",
            "{shown}"
        );
        assert!(lines.iter().all(|l| !l.contains("harness.md")), "{shown}");
    }
}

// mutation: drop `after_a_write` from `write_run`; a repository with a ledger and no index then
// never gets the index.
#[test]
fn an_add_to_a_ledger_that_is_there_makes_a_missing_index() {
    let fx = repo_fixture();
    opt_in(&fx);
    // The entry commits itself, so the repository needs an author.
    git(&fx.root, &["config", "user.name", "t"]);
    git(&fx.root, &["config", "user.email", "t@example.com"]);
    with_skeleton(&fx);
    std::fs::remove_file(fx.root.join(".codescout/harness.md")).unwrap();
    let out = boxed(&fx, &FIRST_ADD);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert_eq!(
        skeleton_lines(&shown)[0],
        "skeleton: made .codescout/harness.md",
        "{shown}"
    );
    assert_eq!(root_entries(&fx.root).len(), 1);
}

// The refusal is the same with and without the opt-in line, and without it the call leaves no
// `.gitignore` either.
// mutation: drop `first_add_refusal`: the refused add then leaves the ledger and the opt-in line. Or
// call `add_opt_in` before the checks of `make_box`.
#[test]
fn a_refused_first_write_leaves_nothing_behind() {
    let no_kind = ["add", "--title", "T"];
    let no_template = ["new", "nope", "knowledge/adr", "--title", "ADR"];
    let anchored = [
        "add", "--title", "T", "--kind", "decision", "--anchor", "nope.rs",
    ];
    // A file outside the repository, whose name a rule of the machine ignores there.
    let ignored = [
        "add", "--title", "T", "--kind", "note", "--attach", "../x.log",
    ];
    let cases = [
        (&no_kind[..], "no entry kind was given"),
        (&["add"], "no entry was given"),
        (&anchored, "the file does not exist"),
        (&ignored, "git ignores docs/boxes/runtime/runtime/files/"),
        (&no_template, "no template named"),
    ];
    for (opted, (args, why)) in [false, true]
        .into_iter()
        .flat_map(|opted| cases.map(|case| (opted, case)))
    {
        let fx = fresh_repository(opted);
        std::fs::write(fx.root.parent().unwrap().join("x.log"), "log\n").unwrap();
        std::fs::write(fx.root.join(".git/info/exclude"), "*.log\n").unwrap();
        for json in [false, true] {
            let flag: &[&str] = if json { &["--json"] } else { &[] };
            let out = boxed(&fx, &[flag, args].concat());
            let shown = text(&out.stdout);
            assert_eq!(out.status.code(), Some(2), "{args:?}: {shown}");
            assert!(shown.contains(why), "{args:?}: {shown}");
            assert!(!shown.contains("skeleton"), "{args:?}: {shown}");
        }
        assert_no_skeleton(&fx.root, &format!("{args:?}"));
        assert_eq!(
            git(&fx.root, &["status", "--porcelain", "-uall"]),
            "",
            "{args:?}"
        );
    }
}

// The core card: exit 2 says that nothing was written. What only a live ledger can judge is refused
// after the make, so that call exits 1 and names the files.
// mutation: keep exit 2 in `write_run` for a refusal with `made` lines.
#[test]
fn a_first_add_refused_after_the_make_exits_1_and_names_what_it_made() {
    for json in [false, true] {
        let fx = fresh_repository(true);
        let mut args = [&FIRST_ADD[..], &["--rel", "supports=nope"]].concat();
        if json {
            args.push("--json");
        }
        let out = boxed(&fx, &args);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{shown}{}", text(&out.stderr));
        assert!(shown.contains("broken_relation_target"), "{shown}");
        assert!(shown.contains(SKELETON_MADE), "{shown}");
        assert!(root_entries(&fx.root).is_empty(), "{shown}");
        // The same call against the ledger that is there now writes nothing: exit 2.
        let again = boxed(&fx, &args);
        assert_eq!(again.status.code(), Some(2), "{}", text(&again.stdout));
    }
}

// mutation: drop the `is_linked_worktree` test of `checkout_refusal` or of `ensure_waiting`; the
// worktree then gets the skeleton files.
#[test]
fn a_first_write_in_a_linked_worktree_makes_no_skeleton_and_names_the_main_checkout() {
    let fx = fresh_repository(true);
    let wt = fx.state.path().join("wt");
    git(&fx.root, &["worktree", "add", "-q", wt.to_str().unwrap()]);
    let main = fx.root.canonicalize().unwrap();
    let out = boxed_at(&fx, &wt, None, &FIRST_ADD);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    let remedy = format!("codescout box --project {} add", main.display());
    assert!(shown.contains(&remedy), "{shown}");
    assert_no_skeleton(&wt, &shown);
    assert_eq!(git(&wt, &["status", "--porcelain", "-uall"]), "");
    // The view of the worktree names the call that works, not the one that is refused here.
    let view = text(&boxed_at(&fx, &wt, None, &[]).stdout);
    assert!(view.contains(&remedy), "{view}");
    assert!(
        !view.contains("box new"),
        "a `new` here makes no ledger: {view}"
    );

    // A box of the branch is made in the worktree, and the skeleton is left to the main checkout.
    let args = ["new", "adr", "knowledge/adr", "--title", "ADR"];
    let out = boxed_at(&fx, &wt, None, &args);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert_eq!(
        skeleton_lines(&shown),
        [format!(
            "skeleton: this is a linked worktree, where the skeleton step makes nothing; make the missing parts with: codescout box --project {} new runtime --title Runtime",
            main.display()
        )],
        "{shown}"
    );
    assert_no_skeleton(&wt, &shown);
    assert_no_skeleton(&fx.root, "the main checkout stays as it was");
    assert_eq!(git(&fx.root, &["status", "--porcelain", "-uall"]), "");
}

// A bare repository has no main checkout to send the call to.
// mutation: give `first_write` or `checkout_refusal` the `add` for a worktree with no main checkout.
#[test]
fn a_worktree_of_a_bare_repository_is_told_to_make_its_own_ledger() {
    let fx = fresh_repository(true);
    let bare = fx.state.path().join("bare.git");
    let wt = fx.state.path().join("wt");
    let (from, to) = (fx.root.to_str().unwrap(), bare.to_str().unwrap());
    git(&fx.root, &["clone", "-q", "--bare", from, to]);
    git(&bare, &["worktree", "add", "-q", wt.to_str().unwrap()]);
    let make = "make it with: codescout box new runtime --title Runtime";
    let view = text(&boxed_at(&fx, &wt, None, &[]).stdout);
    assert!(view.contains(&format!("runtime: none; {make}\n")), "{view}");
    let out = boxed_at(&fx, &wt, None, &FIRST_ADD);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(shown.contains(make), "{shown}");
    let out = boxed_at(&fx, &wt, None, &["new", "runtime", "--title", "Runtime"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let out = boxed_at(&fx, &wt, None, &FIRST_ADD);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
}

// mutation: drop the main-checkout check of the linked-worktree branch of `ensure_waiting`; the
// worktree call then says a line that tells the agent to do nothing.
#[test]
fn a_skeleton_in_a_linked_worktree_is_silent_when_the_main_checkout_has_it() {
    let fx = flush_fixture();
    opt_in(&fx);
    // The worktree is made first, so its checkout lacks the skeleton that main commits after.
    let wt = fx.state.path().join("wt");
    git(&fx.root, &["worktree", "add", "-q", wt.to_str().unwrap()]);
    with_skeleton(&fx);
    let args = ["new", "adr", "knowledge/adr", "--title", "ADR"];
    let out = boxed_at(&fx, &wt, None, &args);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(skeleton_lines(&shown).is_empty(), "{shown}");
    assert_no_skeleton(&wt, &shown);
}

// mutation: force `index_missing` to true in `ensure_waiting`; a worktree that has the skeleton from
// its commit then enters the linked-worktree branch and names a main checkout that lacks it.
#[test]
fn a_linked_worktree_that_has_the_skeleton_adds_when_the_main_checkout_lacks_it_on_disk() {
    let fx = flush_fixture();
    opt_in(&fx);
    with_skeleton(&fx);
    let wt = fx.state.path().join("wt");
    git(&fx.root, &["worktree", "add", "-q", wt.to_str().unwrap()]);
    // The main checkout loses both parts on disk; the worktree keeps its committed copy.
    std::fs::remove_file(fx.root.join(".codescout/harness.md")).unwrap();
    std::fs::remove_dir_all(fx.root.join("docs/boxes/runtime")).unwrap();
    let out = boxed_at(&fx, &wt, None, &FIRST_ADD);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(skeleton_lines(&shown).is_empty(), "{shown}");
    assert_eq!(root_entries(&wt).len(), 1);
    // A write in the worktree makes no index, so its view does not say that one will.
    std::fs::remove_file(wt.join(".codescout/harness.md")).unwrap();
    let view = text(&boxed_at(&fx, &wt, None, &[]).stdout);
    assert!(
        view.contains("The root index .codescout/harness.md is missing.\n"),
        "{view}"
    );
}

// mutation: go on to `root::refusal` when the make failed; the reason is then "make it with: codescout
// box new runtime", which fails for the same reason.
#[test]
fn a_first_add_whose_ledger_cannot_be_made_says_why_and_leaves_no_index() {
    let fx = fresh_repository(true);
    // `docs` is a file, so the ledger folder cannot be made; the index is not blocked.
    std::fs::write(fx.root.join("docs"), "not a folder\n").unwrap();
    let out = boxed(&fx, &FIRST_ADD);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}{}", text(&out.stderr));
    assert!(
        shown.starts_with("NOT DONE — the root ledger was not made: "),
        "{shown}"
    );
    assert!(!fx.root.join(".codescout/harness.md").exists(), "{shown}");
}

// mutation: drop `ignored_lines` from the end of `ensure_waiting`; the ignored index is then silent.
// The step writes the `.hidden/` line of the first box; the bytes assertion pins it.
#[test]
fn a_gitignored_skeleton_index_is_named_with_its_whitelist_line_and_the_line_is_not_added() {
    let fx = repo_fixture();
    opt_in(&fx);
    std::fs::write(fx.root.join(".gitignore"), "/.codescout/*\n").unwrap();
    let out = boxed(&fx, &FIRST_ADD);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(
        shown.contains(
            "skeleton: .gitignore ignores .codescout/harness.md; add the line !/.codescout/harness.md\n"
        ),
        "{shown}"
    );
    // The fixture's own `.gitignore` line is uncommitted, so the commit takes it too: the note says so.
    assert!(
        shown.contains(
            "skeleton: added the line .hidden/ to .gitignore: the local files of a box are never committed; \
             warning: .gitignore also holds changes no commit has (a peer's edit?), and its commit line \
             takes them too: read git diff HEAD -- .gitignore first\n"
        ),
        "the step says why .gitignore is in the commit: {shown}"
    );
    // The way out comes before the add and the commit that need it.
    let at = |needle: &str| {
        shown
            .find(needle)
            .unwrap_or_else(|| panic!("{needle}: {shown}"))
    };
    assert!(
        at("skeleton: .gitignore ignores") < at("skeleton: git add"),
        "{shown}"
    );
    assert!(
        at("skeleton: git add") < at("skeleton: git commit"),
        "{shown}"
    );
    assert_eq!(
        std::fs::read_to_string(fx.root.join(".gitignore")).unwrap(),
        // The whitelist line is not added; the `.hidden/` line of the first box is.
        "/.codescout/*\n.hidden/\n"
    );
}

// mutation: drop the test of the call from `after_a_write`, or `root_form` from `is_root_add`; another
// call of the box CLI then makes the files.
#[test]
fn only_a_first_add_or_new_makes_the_skeleton() {
    let fx = repo_fixture();
    opt_in(&fx);
    let dir = fx.root.join("docs/boxes/l/l");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("readme.md"), LEDGER).unwrap();
    let calls: [&[&str]; 11] = [
        &[],
        &["--json"],
        &["help"],
        &["--help"],
        &["new"],
        &["new", "--help"],
        &["add", "--help"],
        &["check"],
        &["l"],
        &["l", "add", "--title", "T", "--text", "body", "b"],
        &["flush"],
    ];
    for args in calls {
        let _ = boxed(&fx, args);
        assert_no_skeleton(&fx.root, &args.join(" "));
    }
}

// mutation: resolve the repository from the current directory and not from `--project`.
#[test]
fn a_project_flag_makes_the_skeleton_in_the_named_repository() {
    let fx = repo_fixture();
    opt_in(&fx);
    let root = fx.root.to_str().unwrap();
    let elsewhere = fx.state.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let args = [&["--project", root], &FIRST_ADD[..]].concat();
    let out = boxed_at(&fx, &elsewhere, None, &args);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(fx.root.join(".codescout/harness.md").is_file(), "{shown}");
    assert_eq!(root_entries(&fx.root).len(), 1, "{shown}");
    assert!(
        skeleton_lines(&shown)
            .iter()
            .any(|l| l.starts_with("skeleton: git -C ")),
        "{shown}"
    );
    assert!(!elsewhere.join(".codescout").exists());
    assert!(!elsewhere.join("docs").exists());
}

// mutation: make the index without `create_new`, or print `made` for an index that was already
// there; the loser of the race then claims the index too. The race itself cannot be forced through
// two processes, so the deterministic cover is the unit tests of `make_index` and `ensure_with`;
// this test is the end-to-end smoke of the same guards.
#[test]
fn two_skeleton_calls_at_once_leave_one_valid_skeleton() {
    let fx = repo_fixture();
    opt_in(&fx);
    // With a body: `check` reports an open entry that still holds the entry template.
    let body = body_file(&fx, "b\n");
    let add = |title: &'static str| {
        let given = ["--title", title, "--topics", "t", "--text", "body", &body];
        let args = [&["add", "--kind", "note"][..], &given].concat();
        box_command(&fx, &fx.root, None, &args).output().unwrap()
    };
    let (a, b) = std::thread::scope(|s| {
        let a = s.spawn(|| add("Alpha"));
        let b = s.spawn(|| add("Beta"));
        (a.join().unwrap(), b.join().unwrap())
    });
    let mut said_made = 0;
    for out in [&a, &b] {
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
        let lines = skeleton_lines(&shown);
        assert!(
            lines.iter().all(|l| !l.contains("was not made")),
            "the loser says nothing about a refusal: {shown}"
        );
        said_made += lines
            .iter()
            .filter(|l| l.starts_with("skeleton: made") && l.contains(".codescout/harness.md"))
            .count();
    }
    assert_eq!(said_made, 1, "one call made the index");
    assert!(fx.root.join(".codescout/harness.md").is_file());
    assert_eq!(root_entries(&fx.root).len(), 2, "both entries are filed");
    let check = boxed(&fx, &["check"]);
    let shown = text(&check.stdout);
    assert!(shown.contains("no findings"), "{shown}");
}

// mutation: let `entry_home` read a tie inside one collection as no fit, so the write lands in the
// other collection.
#[test]
fn a_write_on_a_box_refuses_a_fragment_that_ties_in_one_collection_and_writes_nothing() {
    let fx = fixture();
    runtime_of(
        &fx,
        &[
            ("runtime", BOX_LEDGER),
            (
                "residuals",
                &box_stream("note").replace("title: Residuals", "title: Notes two"),
            ),
        ],
    );
    let entry = |title: &str| {
        format!("---\nentry_kind: note\ntitle: {title}\nstatus: open\nstatus_since: 2026-11-22\ncreated: 2026-11-22\n---\n")
    };
    for (rel, title) in [
        (
            "docs/boxes/runtime/runtime/2026-11-22-cache-a.md",
            "Cache a",
        ),
        (
            "docs/boxes/runtime/runtime/2026-11-22-cache-b.md",
            "Cache b",
        ),
        (
            "docs/boxes/runtime/residuals/2026-11-22-cache-c.md",
            "Cache c",
        ),
    ] {
        std::fs::write(fx.root.join(rel), entry(title)).unwrap();
    }
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "entries"]);
    let before = docs_files(&fx);
    let out = boxed(&fx, &["runtime", "close", "cache", "done"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}{}", text(&out.stderr));
    assert!(stdout.starts_with("NOT DONE — "), "{stdout}");
    assert!(
        stdout.contains("runtime/runtime")
            && stdout.contains("2026-11-22-cache-a")
            && stdout.contains("2026-11-22-cache-b"),
        "{stdout}"
    );
    assert_eq!(docs_files(&fx), before, "nothing written");
}

// ---- the old layout is refused ----------------------------------------------------------------------

const OLD_LAYOUT_LINE: &str = "NOT DONE — the boxes use the old layout (docs/trackers/<lifecycle>/); run codescout box migrate (a dry run) first";

/// A collection of the old layout: `docs/trackers/<lifecycle>/<key>/readme.md`.
fn old_collection(fx: &Fixture, lifecycle: &str, key: &str) {
    let dir = fx.root.join(format!("docs/trackers/{lifecycle}/{key}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("readme.md"), BUGS).unwrap();
}

/// Every file under the project except `.git`, as sorted relative paths.
fn tree_files(fx: &Fixture) -> Vec<String> {
    let mut out: Vec<String> = entries_under(&fx.root)
        .into_iter()
        .filter(|p| p.is_file() && !p.starts_with(fx.root.join(".git")))
        .map(|p| {
            p.strip_prefix(&fx.root)
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    out.sort();
    out
}

// mutation: skip the refusal for one of the entry points, or let it write before it refuses.
#[test]
fn an_old_layout_refuses_every_box_command() {
    let fx = fixture();
    old_collection(&fx, "ledgers", "bugs");
    let before = tree_files(&fx);
    for args in [
        &[][..],
        &["bugs", "list"][..],
        &["add", r#"{"title":"t","kind":"bug"}"#][..],
    ] {
        let out = boxed(&fx, args);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {stdout}");
        assert_eq!(
            stdout.lines().next(),
            Some(OLD_LAYOUT_LINE),
            "{args:?}: {stdout}"
        );
    }
    assert_eq!(tree_files(&fx), before, "nothing written");
}

#[test]
fn flat_files_under_docs_trackers_temp_do_not_trigger_the_refusal() {
    let fx = fixture();
    let dir = fx.root.join("docs/trackers/temp");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("note.md"), "x\n").unwrap();
    // a folder with no readme is no collection either
    std::fs::create_dir_all(fx.root.join("docs/trackers/ledgers/loose")).unwrap();
    let out = boxed(&fx, &[]);
    assert!(
        !text(&out.stdout).contains("the boxes use the old layout"),
        "{}",
        text(&out.stdout)
    );
}

#[test]
fn help_runs_on_an_old_layout() {
    let fx = fixture();
    old_collection(&fx, "streams", "log");
    let out = boxed(&fx, &["help"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(!stdout.contains("the boxes use the old layout"), "{stdout}");
}

// `migrate` is the binary's own command: a root script `migrate.py` never takes the word, and the
// built-in runs on the old layout (a dry run).
// mutation: decide the skip from the key after `moved` instead of the word as typed, or leave
// `migrate` out of the commands no root script takes.
#[test]
fn a_typed_migrate_runs_on_the_old_layout_even_when_a_root_script_takes_the_word() {
    let fx = fixture();
    identity_repo(&fx);
    let dir = fx.root.join(".codescout/box/scripts");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("migrate.py"), "print('hi')\n").unwrap();
    old_collection(&fx, "ledgers", "bugs");
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "first"]);
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert!(!stdout.contains("hi\n"), "the script did not run: {stdout}");
    assert!(
        stdout.contains("move docs/trackers/ledgers/bugs -> docs/boxes/bugs/bugs (1 file(s))"),
        "{stdout}"
    );
}

// ---- the old verb place ---------------------------------------------------------------------------

const OLD_VERB_REFUSAL: &str = "NOT DONE — the verbs use the old place (.codescout/box/scripts/); run codescout box migrate (a dry run) first\nfound 1 file(s) at the old place, the first .codescout/box/scripts/hello.py\n";

// A verb still at `.codescout/box/scripts/` is refused by every box command but `migrate` and `help`.
// mutation: refuse `migrate` or `help` too, or never refuse.
#[test]
fn a_verb_at_the_old_place_refuses_every_box_command_until_migrate() {
    let fx = fixture();
    identity_repo(&fx);
    let dir = fx.root.join(".codescout/box/scripts");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("hello.py"), "print('hi')\n").unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "first"]);
    for args in [&[][..], &["l/l", "list"], &["l/l", "hello"]] {
        let out = boxed(&fx, args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert_eq!(text(&out.stdout), OLD_VERB_REFUSAL, "{args:?}");
    }
    for args in [&["migrate"][..], &["help"]] {
        let out = boxed(&fx, args);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {shown}");
        assert!(!shown.contains("the verbs use the old place"), "{shown}");
    }
}

// A folder that holds only bytecode is no old place.
#[test]
fn only_bytecode_at_the_old_place_is_not_refused() {
    let fx = fixture();
    let dir = fx.root.join(".codescout/box/scripts/__pycache__");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("hello.cpython-312.pyc"), "x").unwrap();
    let out = boxed(&fx, &[]);
    let shown = text(&out.stdout);
    assert!(!shown.contains("the verbs use the old place"), "{shown}");
    assert_ne!(out.status.code(), Some(2), "{shown}");
}

/// The tool caches a merge leaves at the old verb place, each with one file: git moved the tracked
/// verbs, and the ignored caches stay (`.pytest_cache` ignores itself with its own `.gitignore`).
const LEFT_CACHES: [(&str, &str); 5] = [
    (
        ".codescout/box/scripts/quality/bugs/__pycache__/dupes.cpython-312.pyc",
        "\0",
    ),
    (
        ".codescout/box/scripts/quality/bugs/.pytest_cache/.gitignore",
        "# Created by pytest automatically.\n*\n",
    ),
    (
        ".codescout/box/scripts/quality/bugs/.pytest_cache/v/cache/nodeids",
        "[]\n",
    ),
    (".codescout/box/scripts/.ruff_cache/CACHEDIR.TAG", "tag\n"),
    (".codescout/box/scripts/tests/.mypy_cache/x.json", "{}\n"),
];

/// `boxes_layout_repo` after its verbs moved and the move was committed, with [`LEFT_CACHES`] put
/// back at the old place: the checkout a peer has after merging the move.
fn verbs_moved_with_caches_left() -> Fixture {
    let fx = boxes_layout_repo();
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    run_commit_line(&fx, &stdout);
    assert!(!fx.root.join(".codescout/box/scripts").exists());
    for (rel, body) in LEFT_CACHES {
        put(&fx, rel, body);
    }
    fx
}

fn assert_caches_stand(fx: &Fixture) {
    for (rel, _) in LEFT_CACHES {
        assert!(fx.root.join(rel).is_file(), "{rel} still stands");
    }
}

// Tool caches left at the old verb place lock no box command, and the migrate dry run moves none
// of them, deletes none, and plans only the removal of the old tree; `--apply` removes it.
// mutation: count a `.pytest_cache`, `.mypy_cache` or `.ruff_cache` file as a verb at the old
// place, plan a cache as a verb move, or delete a cache in the dry run.
#[test]
fn tool_caches_left_at_the_old_verb_place_lock_no_box_command() {
    let fx = verbs_moved_with_caches_left();
    for args in [&[][..], &["quality/bugs", "list"]] {
        let out = boxed(&fx, args);
        let shown = text(&out.stdout);
        assert!(
            !shown.contains("the verbs use the old place"),
            "{args:?}: {shown}"
        );
        assert_eq!(out.status.code(), Some(0), "{args:?}: {shown}");
    }
    let out = boxed(&fx, &["quality/bugs", "dupes"]);
    assert_eq!(text(&out.stdout), "dupes\n", "{}", text(&out.stderr));

    let before = tree_bytes(&fx);
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert!(
        !stdout
            .lines()
            .any(|l| l.starts_with("verbs ") || l.starts_with("problem")),
        "{stdout}"
    );
    assert!(
        stdout.lines().any(|l| l
            == "remove .codescout/box/scripts once the verbs moved, with its 4 cache folder(s)"),
        "{stdout}"
    );
    assert_eq!(tree_bytes(&fx), before, "the dry run wrote nothing");
    assert_caches_stand(&fx);

    let out = boxed(&fx, &["migrate", "--apply"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    assert!(!fx.root.join(".codescout/box/scripts").exists());
}

// Beside the caches, one real file at the old place: the gate refuses with the migrate line, the
// dry run plans that file and deletes no cache, `--apply` moves it and removes the caches with the
// emptied old tree, and the gate clears.
// mutation: let the caches hold the old tree (a planned move into a folder that exists), move a
// cache, or leave the old tree.
#[test]
fn a_real_file_beside_the_caches_is_moved_and_the_caches_go_with_the_old_tree() {
    let fx = verbs_moved_with_caches_left();
    put(&fx, ".codescout/box/scripts/local.py", "print('local')\n");
    let out = boxed(&fx, &[]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stdout));
    assert_eq!(
        text(&out.stdout),
        "NOT DONE — the verbs use the old place (.codescout/box/scripts/); run codescout box migrate (a dry run) first\nfound 1 file(s) at the old place, the first .codescout/box/scripts/local.py\n"
    );

    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let verbs: Vec<&str> = stdout.lines().filter(|l| l.starts_with("verbs ")).collect();
    assert_eq!(
        verbs,
        ["verbs .codescout/box/scripts/local.py -> docs/boxes/scripts/local.py"],
        "{stdout}"
    );
    assert!(
        !stdout.lines().any(|l| l.starts_with("problem")),
        "{stdout}"
    );
    assert_caches_stand(&fx);

    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert_eq!(
        std::fs::read_to_string(fx.root.join("docs/boxes/scripts/local.py")).unwrap(),
        "print('local')\n"
    );
    assert!(!fx.root.join(".codescout/box/scripts").exists());
    for dir in ["__pycache__", ".pytest_cache", ".mypy_cache", ".ruff_cache"] {
        assert!(
            !tree_bytes(&fx).iter().any(|(p, _)| p.contains(dir)),
            "{dir} moved along"
        );
    }
    let out = boxed(&fx, &[]);
    let shown = text(&out.stdout);
    assert!(!shown.contains("the verbs use the old place"), "{shown}");
    assert_eq!(out.status.code(), Some(0), "{shown}");
}

// A folder named like a cache that holds a tracked file is no cache: the gate counts the file and
// migrate moves it with its folder.
// mutation: decide a cache by its name alone.
#[test]
fn a_tracked_file_in_a_folder_named_like_a_cache_is_counted() {
    let fx = fixture();
    identity_repo(&fx);
    put(
        &fx,
        ".codescout/box/scripts/tests/.pytest_cache/keep.txt",
        "kept\n",
    );
    git(&fx.root, &["add", "-A"]);
    git(
        &fx.root,
        &[
            "commit",
            "-q",
            "-m",
            "a tracked file in a cache-named folder",
        ],
    );
    let out = boxed(&fx, &[]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stdout));
    assert!(
        text(&out.stdout).ends_with(
            "found 1 file(s) at the old place, the first .codescout/box/scripts/tests/.pytest_cache/keep.txt\n"
        ),
        "{}",
        text(&out.stdout)
    );
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert!(
        stdout
            .lines()
            .any(|l| l == "verbs .codescout/box/scripts/tests -> docs/boxes/scripts/tests"),
        "{stdout}"
    );
    assert!(
        stdout
            .lines()
            .any(|l| l == "remove .codescout/box/scripts once the verbs moved"),
        "{stdout}"
    );
}

// An untracked file left in an old collection verb folder whose new `scripts/` exists: the gate
// refuses, the problem names the count, the first file and the `mv` that clears it, `--apply` is
// refused and moves nothing; after that `mv` the caches left do not count, the gate clears and a
// run removes the old tree.
// mutation: drop the clause that names the file and the exit, or count a cache file in it.
#[test]
fn an_untracked_file_left_in_an_old_verb_folder_whose_place_exists_names_the_mv() {
    let fx = verbs_moved_with_caches_left();
    put(
        &fx,
        ".codescout/box/scripts/quality/bugs/my_draft.py",
        "print('draft')\n",
    );
    let out = boxed(&fx, &[]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stdout));
    assert!(
        text(&out.stdout).ends_with(
            "found 1 file(s) at the old place, the first .codescout/box/scripts/quality/bugs/my_draft.py\n"
        ),
        "{}",
        text(&out.stdout)
    );
    let problem = "problem: docs/boxes/quality/bugs/scripts exists; .codescout/box/scripts/quality/bugs cannot move there: it still holds 1 file(s) git does not track, the first .codescout/box/scripts/quality/bugs/my_draft.py; mv each into docs/boxes/quality/bugs/scripts/ (or remove it), then run codescout box migrate again";
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let problems: Vec<&str> = stdout
        .lines()
        .filter(|l| l.starts_with("problem"))
        .collect();
    assert_eq!(problems, [problem], "{stdout}");
    let before = tree_bytes(&fx);
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(stdout.lines().any(|l| l == problem), "{stdout}");
    assert_eq!(tree_bytes(&fx), before, "nothing moved");

    std::fs::rename(
        fx.root
            .join(".codescout/box/scripts/quality/bugs/my_draft.py"),
        fx.root.join("docs/boxes/quality/bugs/scripts/my_draft.py"),
    )
    .unwrap();
    let out = boxed(&fx, &[]);
    let shown = text(&out.stdout);
    assert!(!shown.contains("the verbs use the old place"), "{shown}");
    assert_eq!(out.status.code(), Some(0), "{shown}");
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert!(
        !stdout
            .lines()
            .any(|l| l.starts_with("problem") || l.starts_with("verbs ")),
        "{stdout}"
    );
    let out = boxed(&fx, &["migrate", "--apply"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(
        stdout.lines().last(),
        Some("nothing to migrate"),
        "{stdout}"
    );
}

// A tracked file still in an old collection verb folder whose new `scripts/` exists is the verb
// twice: the problem says git still tracks it there and names the way out.
// mutation: name a tracked file as one git does not track, or drop the exit.
#[test]
fn a_tracked_file_left_in_an_old_verb_folder_whose_place_exists_names_git() {
    let fx = verbs_moved_with_caches_left();
    put(
        &fx,
        ".codescout/box/scripts/quality/bugs/dupes.py",
        "print('dupes')\n",
    );
    git(
        &fx.root,
        &["add", "--", ".codescout/box/scripts/quality/bugs/dupes.py"],
    );
    git(&fx.root, &["commit", "-q", "-m", "the verb twice"]);
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    let problems: Vec<&str> = stdout
        .lines()
        .filter(|l| l.starts_with("problem"))
        .collect();
    assert_eq!(
        problems,
        ["problem: docs/boxes/quality/bugs/scripts exists; .codescout/box/scripts/quality/bugs cannot move there: git still tracks .codescout/box/scripts/quality/bugs/dupes.py there; git rm or git mv each into docs/boxes/quality/bugs/scripts/, then run codescout box migrate again"],
        "{stdout}"
    );
}

// `tests` is a free key: a collection of that name is made, opened and checked clean.
#[test]
fn a_collection_named_tests_can_be_made_opened_and_checked_clean() {
    let fx = repo_fixture();
    opt_in(&fx);
    let made = boxed(&fx, &["new", "worklog", "x/tests", "--title", "T"]);
    assert_eq!(made.status.code(), Some(0), "{}", text(&made.stdout));
    let opened = boxed(&fx, &["x/tests"]);
    assert_eq!(opened.status.code(), Some(0), "{}", text(&opened.stdout));
    let checked = boxed(&fx, &["x/tests", "check"]);
    assert_eq!(checked.status.code(), Some(0), "{}", text(&checked.stdout));
    let root = boxed(&fx, &[]);
    let shown = text(&root.stdout);
    assert!(!shown.contains("unreachable"), "{shown}");
}

/// A repository with a verb at `docs/boxes/scripts/x.py` and a link `.codescout/box/scripts` to it
/// (`target`: what the link points at), committed. Returns the fixture.
fn repo_with_old_place_link(target: &str) -> Fixture {
    let fx = fixture();
    identity_repo(&fx);
    let dir = fx.root.join("docs/boxes/scripts");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("x.py"), "print('x')\n").unwrap();
    std::fs::create_dir_all(fx.root.join(".codescout/box")).unwrap();
    std::os::unix::fs::symlink(target, fx.root.join(".codescout/box/scripts")).unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "first"]);
    fx
}

const OLD_VERB_LINK_REFUSAL: &str =
    "NOT DONE — .codescout/box/scripts is a link; remove it: rm .codescout/box/scripts\n";

// A link at the old verb place is refused with the way out, in text and in JSON, and is never
// followed to list the files at its target.
// mutation: follow the link (read_dir of the place) instead of reading it with symlink_metadata.
#[test]
fn a_link_at_the_old_verb_place_is_refused_with_rm_and_never_followed() {
    let fx = repo_with_old_place_link("../../docs/boxes/scripts");
    let out = boxed(&fx, &[]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(text(&out.stdout), OLD_VERB_LINK_REFUSAL);
    let out = boxed(&fx, &["--json"]);
    assert_eq!(out.status.code(), Some(2));
    let v: serde_json::Value = serde_json::from_str(&text(&out.stdout)).unwrap();
    assert_eq!(v["done"], false);
    assert_eq!(
        v["not_done"],
        ".codescout/box/scripts is a link; remove it: rm .codescout/box/scripts"
    );
    assert_eq!(
        v["old_verb_place"],
        serde_json::json!([".codescout/box/scripts"])
    );
}

// A dangling link is the same refusal.
#[test]
fn a_dangling_link_at_the_old_verb_place_is_refused_the_same() {
    let fx = repo_with_old_place_link("../../nowhere");
    let out = boxed(&fx, &[]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(text(&out.stdout), OLD_VERB_LINK_REFUSAL);
}

// `migrate`, a dry run or `--apply`, refuses the link before any plan: nothing moves and the
// target stays as it was.
// mutation: build the plan through the link.
#[test]
fn migrate_refuses_a_link_at_the_old_verb_place_and_moves_nothing() {
    let fx = repo_with_old_place_link("../../docs/boxes/scripts");
    let target = fx.root.join("docs/boxes/scripts");
    let snapshot = || -> Vec<(String, Vec<u8>)> {
        let mut v: Vec<_> = std::fs::read_dir(&target)
            .unwrap()
            .map(|e| {
                let p = e.unwrap().path();
                (p.display().to_string(), std::fs::read(&p).unwrap())
            })
            .collect();
        v.sort();
        v
    };
    let before = snapshot();
    let status = || git(&fx.root, &["status", "--porcelain"]);
    for args in [&["migrate"][..], &["migrate", "--apply"]] {
        let out = boxed(&fx, args);
        assert_eq!(
            out.status.code(),
            Some(2),
            "{args:?}: {}",
            text(&out.stdout)
        );
        assert_eq!(text(&out.stdout), OLD_VERB_LINK_REFUSAL, "{args:?}");
        assert_eq!(snapshot(), before, "{args:?}");
        assert_eq!(status(), "", "{args:?}");
    }
    assert!(
        std::fs::symlink_metadata(fx.root.join(".codescout/box/scripts"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

// After `rm` of the link the gate clears; a plain folder with a file is refused as before.
#[test]
fn removing_the_link_at_the_old_verb_place_clears_the_gate() {
    let fx = repo_with_old_place_link("../../docs/boxes/scripts");
    std::fs::remove_file(fx.root.join(".codescout/box/scripts")).unwrap();
    let out = boxed(&fx, &[]);
    let shown = text(&out.stdout);
    assert!(!shown.contains("old place"), "{shown}");
    assert!(!shown.contains("is a link"), "{shown}");
    assert_ne!(out.status.code(), Some(2), "{shown}");
    let dir = fx.root.join(".codescout/box/scripts");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("hello.py"), "x\n").unwrap();
    let out = boxed(&fx, &[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stdout).starts_with("NOT DONE — the verbs use the old place"));
}

// ---- codescout box migrate ------------------------------------------------------------------------

/// The readme of an old ledger: no `lifetime:` line, which the folder `ledgers/` stood for.
const OLD_BUGS: &str = "---\ntitle: Bugs\nentry_kinds: [bug]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n---\nBody.\n";
/// The readme of an old stream.
const OLD_RECON: &str = "---\ntitle: Recon\nexit_when: the plan holds\nentry_kinds: [friction]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nBody.\n";

fn old_entry(kind: &str, status: &str) -> String {
    format!(
        "---\nentry_kind: {kind}\ntitle: t\nstatus: {status}\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n---\nBody.\n"
    )
}

/// A real repository with the old layout, everything committed: the ledger `bugs` (two live
/// entries, one archived, a verb folder), the stream `recon` (one entry) and a note that cites a bug
/// and the stream by path.
fn old_layout_repo() -> Fixture {
    let fx = fixture();
    identity_repo(&fx);
    put(&fx, "docs/trackers/ledgers/bugs/readme.md", OLD_BUGS);
    put(
        &fx,
        "docs/trackers/ledgers/bugs/2026-11-10-x.md",
        &old_entry("bug", "open"),
    );
    put(
        &fx,
        "docs/trackers/ledgers/bugs/2026-11-11-y.md",
        &old_entry("bug", "open"),
    );
    put(
        &fx,
        "docs/trackers/ledgers/bugs/archive/2026-11-01-old.md",
        &old_entry("bug", "fixed"),
    );
    put(&fx, "docs/trackers/streams/recon/readme.md", OLD_RECON);
    put(
        &fx,
        "docs/trackers/streams/recon/2026-11-12-f.md",
        &old_entry("friction", "open"),
    );
    put(
        &fx,
        ".codescout/box/scripts/bugs/dupes.py",
        "\"\"\"Find duplicate bugs.\"\"\"\nprint('dupes')\n",
    );
    put(
        &fx,
        "docs/notes.md",
        "See docs/trackers/ledgers/bugs/2026-11-10-x.md and the stream docs/trackers/streams/recon.\nThe fixed one: docs/trackers/ledgers/bugs/archive/2026-11-01-old.md\n",
    );
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "first"]);
    fx
}

/// Every file under the project except `.git` and the write lock's own files, with its bytes.
fn tree_bytes(fx: &Fixture) -> Vec<(String, Vec<u8>)> {
    tree_files(fx)
        .into_iter()
        .filter(|p| !p.starts_with(".codescout/write"))
        .map(|p| {
            let bytes = std::fs::read(fx.root.join(&p)).unwrap();
            (p, bytes)
        })
        .collect()
}

/// `git status --porcelain` without the write lock's own files.
fn status_lines(fx: &Fixture) -> Vec<String> {
    git(
        &fx.root,
        &["status", "--porcelain", "--untracked-files=all"],
    )
    .lines()
    .filter(|l| !l.contains(".codescout/write"))
    .map(str::to_string)
    .collect()
}

/// The `.md` files of a collection folder that are not its readme, its `archive/` included.
fn entry_count(fx: &Fixture, rel: &str) -> usize {
    entries_under(&fx.root.join(rel))
        .into_iter()
        .filter(|p| {
            p.is_file()
                && p.extension().is_some_and(|e| e == "md")
                && p.file_name().is_some_and(|n| n != "readme.md")
        })
        .count()
}

/// Run the `commit:` line of an applied migrate's output in the fixture.
fn run_commit_line(fx: &Fixture, stdout: &str) {
    let line = stdout
        .lines()
        .find_map(|l| l.strip_prefix("commit: "))
        .unwrap_or_else(|| panic!("no commit line: {stdout}"));
    let out = Command::new("sh")
        .arg("-c")
        .arg(line)
        .current_dir(&fx.root)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{line}: {}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
}

// mutation: write anything in the dry run (a readme, a rewrite, a move), or leave a planned move,
// readme, box, verb folder or rewrite out of the lines.
#[test]
fn migrate_dry_run_writes_nothing_and_lists_every_move() {
    let fx = old_layout_repo();
    let before = tree_bytes(&fx);
    let status = status_lines(&fx);
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let lines: Vec<&str> = stdout.lines().collect();
    // Two collections and no mapping: the line says that `--mapping` groups them, and how.
    assert!(
        lines.first().is_some_and(|l| l.starts_with(
            "mapping: none (every collection becomes a box of one); --mapping <file> groups them: "
        )),
        "{stdout}"
    );
    for want in [
        "move docs/trackers/ledgers/bugs -> docs/boxes/bugs/bugs (4 file(s))",
        "move docs/trackers/streams/recon -> docs/boxes/recon/recon (2 file(s))",
        "readme docs/boxes/bugs/bugs/readme.md: lifetime ledger",
        "readme docs/boxes/recon/recon/readme.md: lifetime stream",
        "box docs/boxes/bugs/readme.md",
        "box docs/boxes/recon/readme.md",
        "verbs .codescout/box/scripts/bugs -> docs/boxes/bugs/bugs/scripts",
        "rewrite docs/notes.md: 3 citation(s)",
    ] {
        assert!(lines.contains(&want), "missing {want:?}:\n{stdout}");
    }
    assert!(
        lines.iter().any(
            |l| l.starts_with("rewrite docs/boxes/bugs/bugs/2026-11-01-old.md: ")
                && l.contains("archived: ")
        ),
        "the archived entry gains its line: {stdout}"
    );
    assert!(
        lines.last().is_some_and(|l| l.starts_with("summary: ")),
        "{stdout}"
    );
    assert_eq!(tree_bytes(&fx), before, "the dry run wrote nothing");
    assert_eq!(status_lines(&fx), status, "git status is unchanged");
    // `tree_bytes` leaves the lock's files out: a dry run takes no lock, so it makes none.
    assert!(
        !fx.root.join(".codescout/write.lock").exists(),
        "the dry run took the lock"
    );
}

// mutation: move with a plain rename (no `R` in git status), drop a file, leave the readme without
// its `lifetime:` line, or leave the citation old.
#[test]
fn migrate_apply_moves_with_git_mv_and_keeps_entry_counts() {
    let fx = old_layout_repo();
    let counts = [
        entry_count(&fx, "docs/trackers/ledgers/bugs"),
        entry_count(&fx, "docs/trackers/streams/recon"),
    ];
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let status = status_lines(&fx);
    for moved in [
        "docs/trackers/ledgers/bugs/2026-11-10-x.md -> docs/boxes/bugs/bugs/2026-11-10-x.md",
        "docs/trackers/streams/recon/2026-11-12-f.md -> docs/boxes/recon/recon/2026-11-12-f.md",
        ".codescout/box/scripts/bugs/dupes.py -> docs/boxes/bugs/bugs/scripts/dupes.py",
    ] {
        assert!(
            status
                .iter()
                .any(|l| l.starts_with('R') && l.ends_with(moved)),
            "a staged rename {moved}: {status:#?}"
        );
    }
    assert_eq!(
        [
            entry_count(&fx, "docs/boxes/bugs/bugs"),
            entry_count(&fx, "docs/boxes/recon/recon"),
        ],
        counts
    );
    assert!(!fx.root.join("docs/trackers/ledgers/bugs").exists());
    assert!(!fx.root.join("docs/boxes/bugs/bugs/archive").exists());
    let readme = std::fs::read_to_string(fx.root.join("docs/boxes/bugs/bugs/readme.md")).unwrap();
    assert!(readme.contains("\nlifetime: ledger\n"), "{readme}");
    let archived =
        std::fs::read_to_string(fx.root.join("docs/boxes/bugs/bugs/2026-11-01-old.md")).unwrap();
    assert!(archived.contains("\narchived: "), "{archived}");
    let notes = std::fs::read_to_string(fx.root.join("docs/notes.md")).unwrap();
    assert_eq!(
        notes,
        "See docs/boxes/bugs/bugs/2026-11-10-x.md and the stream docs/boxes/recon/recon.\nThe fixed one: docs/boxes/bugs/bugs/2026-11-01-old.md\n"
    );
    for key in ["bugs", "recon"] {
        let out = boxed(&fx, &[key, "check"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "check {key}: {}{}",
            text(&out.stdout),
            text(&out.stderr)
        );
    }
    // The old layout is gone, so a box command runs.
    let out = boxed(&fx, &["bugs", "list"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    // Nothing was committed; the printed line commits all of it.
    assert_eq!(git(&fx.root, &["rev-list", "--count", "HEAD"]), "1");
    run_commit_line(&fx, &stdout);
    assert_eq!(status_lines(&fx), Vec::<String>::new());
}

/// A mapping file outside the project: `quality` holds `bugs` and `recon`.
fn quality_mapping(fx: &Fixture) -> std::path::PathBuf {
    let path = fx.state.path().join("mapping.json");
    std::fs::write(&path, "{\"boxes\": {\"quality\": [\"bugs\", \"recon\"]}}\n").unwrap();
    path
}

// mutation: ignore the mapping (each collection its own box), or write no box readme for the box
// the mapping names.
#[test]
fn migrate_with_a_mapping_groups_collections() {
    let fx = old_layout_repo();
    let mapping = quality_mapping(&fx);
    let out = boxed(&fx, &["migrate", "--mapping", mapping.to_str().unwrap()]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert_eq!(
        stdout.lines().next(),
        Some(format!("mapping: {} (1 box)", mapping.display()).as_str())
    );
    for want in [
        "move docs/trackers/ledgers/bugs -> docs/boxes/quality/bugs (4 file(s))",
        "move docs/trackers/streams/recon -> docs/boxes/quality/recon (2 file(s))",
        "box docs/boxes/quality/readme.md",
        "verbs .codescout/box/scripts/bugs -> docs/boxes/quality/bugs/scripts",
    ] {
        assert!(
            stdout.lines().any(|l| l == want),
            "missing {want:?}:\n{stdout}"
        );
    }
    let out = boxed(
        &fx,
        &["migrate", "--mapping", mapping.to_str().unwrap(), "--apply"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    assert!(fx.root.join("docs/boxes/quality/readme.md").is_file());
    assert!(fx.root.join("docs/boxes/quality/bugs/readme.md").is_file());
    assert!(fx.root.join("docs/boxes/quality/recon/readme.md").is_file());
    assert!(fx
        .root
        .join("docs/boxes/quality/bugs/scripts/dupes.py")
        .is_file());
    let out = boxed(&fx, &["quality/bugs", "check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
}

// mutation: write no mapping on apply, write it reformatted, or read none on the next run.
#[test]
fn the_mapping_is_kept_for_the_next_run() {
    let fx = old_layout_repo();
    let mapping = quality_mapping(&fx);
    let out = boxed(
        &fx,
        &["migrate", "--mapping", mapping.to_str().unwrap(), "--apply"],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert_eq!(
        std::fs::read(fx.root.join(".codescout/box/migrate.json")).unwrap(),
        std::fs::read(&mapping).unwrap(),
        "the mapping is kept byte for byte"
    );
    run_commit_line(&fx, &stdout);
    assert_eq!(status_lines(&fx), Vec::<String>::new(), "it was committed");
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        [
            "mapping: .codescout/box/migrate.json (1 box)",
            "nothing to migrate"
        ]
    );
}

// Review Focus 4: a branch that files an entry in the old folder after the move is folded in by a
// second run, which moves the entry to the collection the mapping names and rewrites its citation.
// mutation: skip an old folder without a readme, move it to a box of its own, or leave the
// citation old.
#[test]
fn a_late_branch_entry_is_folded_in_by_a_second_run() {
    let fx = old_layout_repo();
    let mapping = quality_mapping(&fx);
    let out = boxed(
        &fx,
        &["migrate", "--mapping", mapping.to_str().unwrap(), "--apply"],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    run_commit_line(&fx, &stdout);
    // The late branch lands: an entry in the old folder, and a note that cites it.
    put(
        &fx,
        "docs/trackers/ledgers/bugs/2026-12-01-late.md",
        &old_entry("bug", "open"),
    );
    put(
        &fx,
        "docs/late.md",
        "The late one: docs/trackers/ledgers/bugs/2026-12-01-late.md\nAn old one: docs/trackers/streams/recon/2026-11-12-f.md\n",
    );
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "late"]);

    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert!(
        stdout
            .lines()
            .any(|l| l == "move docs/trackers/ledgers/bugs -> docs/boxes/quality/bugs (1 file(s))"),
        "{stdout}"
    );
    assert!(fx
        .root
        .join("docs/boxes/quality/bugs/2026-12-01-late.md")
        .is_file());
    assert!(!fx.root.join("docs/trackers/ledgers/bugs").exists());
    // The citation of the late entry, and one of a collection the first run moved (`recon`, which
    // has no old folder left), are both rewritten.
    assert_eq!(
        std::fs::read_to_string(fx.root.join("docs/late.md")).unwrap(),
        "The late one: docs/boxes/quality/bugs/2026-12-01-late.md\nAn old one: docs/boxes/quality/recon/2026-11-12-f.md\n"
    );
    run_commit_line(&fx, &stdout);

    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert_eq!(
        stdout.lines().last(),
        Some("nothing to migrate"),
        "{stdout}"
    );
}

// A late branch cites collections by their old keys after the first run: `[[bugs]]` (its folder
// comes back with the late entry) and `[[recon]]` (no old folder left). The rerun rewrites both like
// the first run rewrote them, so no citation is left dead.
// mutation: rewrite the old keys only of collections that move with their readme in this run.
#[test]
fn a_rerun_rewrites_the_old_collection_keys_a_late_branch_cites() {
    let fx = old_layout_repo();
    let mapping = quality_mapping(&fx);
    let out = boxed(
        &fx,
        &["migrate", "--mapping", mapping.to_str().unwrap(), "--apply"],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    run_commit_line(&fx, &stdout);
    put(
        &fx,
        "docs/trackers/ledgers/bugs/2026-12-01-late.md",
        "---\nentry_kind: bug\ntitle: t\nstatus: open\nstatus_since: 2026-12-01\ncreated: 2026-12-01\n---\nSee [[bugs]] and [[recon]].\n",
    );
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "late"]);
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let late = std::fs::read_to_string(fx.root.join("docs/boxes/quality/bugs/2026-12-01-late.md"))
        .unwrap();
    assert!(
        late.ends_with("See [[quality-bugs]] and [[quality-recon]].\n"),
        "{late}\n{stdout}"
    );
    run_commit_line(&fx, &stdout);
    let out = boxed(&fx, &["migrate"]);
    assert_eq!(
        text(&out.stdout).lines().last(),
        Some("nothing to migrate"),
        "{}",
        text(&out.stdout)
    );
}

// A late branch lands an entry in an old folder after the migration: the folder holds no readme,
// and the box views and `check` refuse with the old-layout line instead of reading past it.
// mutation: count only an old folder that holds a readme.
#[test]
fn a_late_entry_in_an_old_folder_refuses_every_box_view_until_migrate() {
    let fx = old_layout_repo();
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    run_commit_line(&fx, &stdout);
    put(
        &fx,
        "docs/trackers/ledgers/bugs/2026-12-01-late.md",
        &old_entry("bug", "open"),
    );
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "late"]);
    for args in [&[][..], &["bugs", "list"][..], &["bugs", "check"][..]] {
        let out = boxed(&fx, args);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {stdout}");
        assert_eq!(
            stdout.lines().next(),
            Some(OLD_LAYOUT_LINE),
            "{args:?}: {stdout}"
        );
    }
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    run_commit_line(&fx, &stdout);
    let out = boxed(&fx, &["bugs", "list"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
}

// mutation: skip the uncommitted check, check only the moved files, or write before it.
#[test]
fn migrate_refuses_over_uncommitted_changes_it_would_write() {
    let fx = old_layout_repo();
    // An edit not committed, in a file whose citations the migration rewrites.
    put(
        &fx,
        "docs/notes.md",
        "Edited. See docs/trackers/ledgers/bugs/2026-11-10-x.md\n",
    );
    let before = tree_bytes(&fx);
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(stdout.starts_with("NOT DONE — "), "{stdout}");
    assert!(stdout.contains("docs/notes.md"), "names the path: {stdout}");
    assert_eq!(tree_bytes(&fx), before, "nothing written");
}

// mutation: move a folder whose destination exists, or move some folders before the refusal.
#[test]
fn a_destination_that_already_exists_refuses_before_anything_moves() {
    let fx = old_layout_repo();
    let mapping = quality_mapping(&fx);
    put(
        &fx,
        "docs/boxes/quality/bugs/scripts/other.py",
        "print(1)\n",
    );
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "a folder in the way"]);
    let before = tree_bytes(&fx);
    let out = boxed(
        &fx,
        &["migrate", "--mapping", mapping.to_str().unwrap(), "--apply"],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(
        stdout.contains("docs/boxes/quality/bugs/scripts exists"),
        "{stdout}"
    );
    assert_eq!(tree_bytes(&fx), before, "nothing moved");
}

/// A real repository already on `docs/boxes/`, everything committed, whose verbs are still at the
/// old place: the collection `quality/bugs` with a verb and its test, and a root verb with its
/// test.
fn boxes_layout_repo() -> Fixture {
    let fx = fixture();
    identity_repo(&fx);
    put(
        &fx,
        "docs/boxes/quality/readme.md",
        "---\nkind: box\ntitle: Quality\n---\n",
    );
    put(&fx, "docs/boxes/quality/bugs/readme.md", BUGS);
    put(
        &fx,
        ".codescout/box/scripts/quality/bugs/dupes.py",
        "\"\"\"Find duplicate bugs.\"\"\"\nprint('dupes')\n",
    );
    put(
        &fx,
        ".codescout/box/scripts/quality/bugs/tests/test_dupes.py",
        "def test(): pass\n",
    );
    put(&fx, ".codescout/box/scripts/measure.py", "print('m')\n");
    put(
        &fx,
        ".codescout/box/scripts/tests/test_measure.py",
        "def test(): pass\n",
    );
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "first"]);
    fx
}

// A repository already on `docs/boxes/` has work to do while it holds the old scripts folder: the
// dry run lists each verb move and writes nothing; `--apply` moves them with `git mv`, so the
// tracked files stay tracked; the old folder is gone; the commit line commits it all, and a rerun
// reports nothing to do.
// mutation: plan nothing when no tracker folder moves, move with a plain rename, leave the old
// scripts folder, or leave a moved path out of the commit line.
#[test]
fn migrate_moves_the_verbs_of_a_docs_boxes_repository_into_the_box_folders() {
    let fx = boxes_layout_repo();
    let before = tree_bytes(&fx);
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let lines: Vec<&str> = stdout.lines().collect();
    for want in [
        "verbs .codescout/box/scripts/measure.py -> docs/boxes/scripts/measure.py",
        "verbs .codescout/box/scripts/quality/bugs -> docs/boxes/quality/bugs/scripts",
        "verbs .codescout/box/scripts/tests -> docs/boxes/scripts/tests",
        "remove .codescout/box/scripts once the verbs moved",
    ] {
        assert!(lines.contains(&want), "missing {want:?}:\n{stdout}");
    }
    assert!(
        lines.last().is_some_and(|l| l.starts_with("summary: ")
            && l.contains("3 verb move(s)")
            && l.contains("a dry run, nothing written")),
        "{stdout}"
    );
    assert_eq!(tree_bytes(&fx), before, "the dry run wrote nothing");

    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let status = status_lines(&fx);
    for moved in [
        ".codescout/box/scripts/quality/bugs/dupes.py -> docs/boxes/quality/bugs/scripts/dupes.py",
        ".codescout/box/scripts/quality/bugs/tests/test_dupes.py -> docs/boxes/quality/bugs/scripts/tests/test_dupes.py",
        ".codescout/box/scripts/measure.py -> docs/boxes/scripts/measure.py",
        ".codescout/box/scripts/tests/test_measure.py -> docs/boxes/scripts/tests/test_measure.py",
    ] {
        assert!(
            status
                .iter()
                .any(|l| l.starts_with('R') && l.ends_with(moved)),
            "a staged rename {moved}: {status:#?}"
        );
    }
    assert!(!fx.root.join(".codescout/box/scripts").exists());
    run_commit_line(&fx, &stdout);
    assert_eq!(status_lines(&fx), Vec::<String>::new(), "it was committed");
    let out = boxed(&fx, &["quality/bugs", "dupes"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "dupes\n");
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert_eq!(
        stdout.lines().last(),
        Some("nothing to migrate"),
        "{stdout}"
    );
}

// mutation: plan the move of a folder whose collection is gone, or move the others before the
// refusal.
#[test]
fn a_verb_folder_whose_collection_is_gone_is_a_problem_and_nothing_moves() {
    let fx = boxes_layout_repo();
    put(
        &fx,
        ".codescout/box/scripts/quality/gone/x.py",
        "print(1)\n",
    );
    git(&fx.root, &["add", "-A"]);
    git(
        &fx.root,
        &["commit", "-q", "-m", "a folder of no collection"],
    );
    let before = tree_bytes(&fx);
    let problem = "problem: .codescout/box/scripts/quality/gone holds the verbs of quality/gone, and no collection docs/boxes/quality/gone exists; move them by hand or remove them";
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.lines().any(|l| l == problem), "{stdout}");
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(
        stdout.starts_with("NOT DONE — the plan holds 1 problem(s)"),
        "{stdout}"
    );
    assert!(stdout.lines().any(|l| l == problem), "{stdout}");
    assert_eq!(tree_bytes(&fx), before, "nothing moved");
}

// An older codescout stopped after its verb stage: it nested `.codescout/box/scripts/bugs` (a box of
// one) as `.codescout/box/scripts/bugs/bugs` and left the collection folder. The one-level folder
// would move whole, one level too deep, so the dry run lists a problem that names the move back,
// `--apply` refuses before any write, and after that move the run lands the verbs where they
// belong.
// mutation: move the nested folder whole, guess its place, or name a move that does not restore it.
#[test]
fn a_verb_folder_an_older_run_nested_is_refused_with_the_move_that_restores_it() {
    let fx = old_layout_repo();
    git(
        &fx.root,
        &[
            "mv",
            ".codescout/box/scripts/bugs",
            ".codescout/box/scripts/bugs.tmp",
        ],
    );
    std::fs::create_dir_all(fx.root.join(".codescout/box/scripts/bugs")).unwrap();
    git(
        &fx.root,
        &[
            "mv",
            ".codescout/box/scripts/bugs.tmp",
            ".codescout/box/scripts/bugs/bugs",
        ],
    );
    git(
        &fx.root,
        &["commit", "-q", "-m", "an older run's verb stage"],
    );
    let before = tree_bytes(&fx);
    let command = "git mv .codescout/box/scripts/bugs/bugs .codescout/box/scripts/bugs.up && rmdir .codescout/box/scripts/bugs && git mv .codescout/box/scripts/bugs.up .codescout/box/scripts/bugs";
    let problem = format!(
        "problem: .codescout/box/scripts/bugs/bugs holds the verbs of bugs/bugs that an older codescout moved there; move it up one level, then run again: {command}"
    );
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.lines().any(|l| l == problem), "{stdout}");
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(stdout.lines().any(|l| l == problem), "{stdout}");
    assert_eq!(tree_bytes(&fx), before, "nothing moved");

    let out = Command::new("sh")
        .arg("-c")
        .arg(command)
        .current_dir(&fx.root)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    git(&fx.root, &["commit", "-q", "-m", "the verbs one level up"]);
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(fx
        .root
        .join("docs/boxes/bugs/bugs/scripts/dupes.py")
        .is_file());
    assert!(!fx.root.join("docs/boxes/bugs/bugs/scripts/bugs").exists());
    assert!(!fx.root.join(".codescout/box/scripts").exists());
}

// The printed commit line of a verb move stages exactly the moved paths: the tracked verbs at their
// new place, the untracked verb of a tracked verb folder (the dry run says the line adds it), and
// not the wholly untracked verb folder (the dry run says it stays untracked).
// mutation: list an untracked verb the line adds as staying untracked, or the other way round.
#[test]
fn the_commit_line_of_a_verb_move_stages_exactly_what_the_dry_run_says() {
    let fx = boxes_layout_repo();
    put(&fx, "docs/boxes/quality/recon/readme.md", BUGS);
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "recon"]);
    put(&fx, ".codescout/box/scripts/quality/bugs/draft.py", "d\n");
    put(&fx, ".codescout/box/scripts/quality/recon/r.py", "r\n");
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    for want in [
        "by hand docs/boxes/quality/bugs/scripts/draft.py: untracked; it moves with its folder, and the commit line adds it",
        "by hand docs/boxes/quality/recon/scripts/r.py: untracked; it moves, and stays untracked: the commit line does not add it",
    ] {
        assert!(stdout.lines().any(|l| l == want), "missing {want:?}:\n{stdout}");
    }
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    run_commit_line(&fx, &stdout);
    let committed = git(
        &fx.root,
        &["show", "--no-renames", "--name-status", "--format=", "HEAD"],
    );
    let mut committed: Vec<&str> = committed.lines().filter(|l| !l.is_empty()).collect();
    committed.sort();
    assert_eq!(
        committed,
        [
            "A\tdocs/boxes/quality/bugs/scripts/draft.py",
            "A\tdocs/boxes/quality/bugs/scripts/dupes.py",
            "A\tdocs/boxes/quality/bugs/scripts/tests/test_dupes.py",
            "A\tdocs/boxes/scripts/measure.py",
            "A\tdocs/boxes/scripts/tests/test_measure.py",
            "D\t.codescout/box/scripts/measure.py",
            "D\t.codescout/box/scripts/quality/bugs/dupes.py",
            "D\t.codescout/box/scripts/quality/bugs/tests/test_dupes.py",
            "D\t.codescout/box/scripts/tests/test_measure.py",
        ]
    );
    assert_eq!(
        status_lines(&fx),
        ["?? docs/boxes/quality/recon/scripts/r.py"]
    );
}

// mutation: leave the untracked file behind, or say nothing of it.
#[test]
fn an_untracked_file_in_an_old_collection_moves_and_is_listed_by_hand() {
    let fx = old_layout_repo();
    put(
        &fx,
        "docs/trackers/ledgers/bugs/2026-11-20-draft.md",
        &old_entry("bug", "open"),
    );
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(
        stdout.lines().any(|l| l
            == "by hand docs/boxes/bugs/bugs/2026-11-20-draft.md: untracked; it moves with its folder, and the commit line adds it"),
        "{stdout}"
    );
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(fx
        .root
        .join("docs/boxes/bugs/bugs/2026-11-20-draft.md")
        .is_file());
    assert!(!fx.root.join("docs/trackers/ledgers/bugs").exists());
    // What the line said: the printed commit line adds it.
    run_commit_line(&fx, &stdout);
    assert_eq!(
        git(
            &fx.root,
            &["ls-files", "docs/boxes/bugs/bugs/2026-11-20-draft.md"]
        ),
        "docs/boxes/bugs/bugs/2026-11-20-draft.md"
    );
    assert_eq!(status_lines(&fx), Vec::<String>::new());
}

// A repository that used `add --attach` and `--attach --hidden`: the committed `files/<entry>/` and
// the ignored `.hidden/<entry>/` move with their collection to the same place below it, the
// citation of an attached file is rewritten, and the commit line leaves the hidden file out.
// mutation: refuse the entry files as a folder below the collection, leave the hidden file behind,
// or list it as a file the commit line adds.
#[test]
fn migrate_moves_the_entry_files_of_a_collection_with_it() {
    let fx = old_layout_repo();
    put(&fx, ".gitignore", ".hidden/\n");
    put(
        &fx,
        "docs/trackers/ledgers/bugs/files/2026-11-10-x/a.txt",
        "attached\n",
    );
    put(
        &fx,
        "docs/attached.md",
        "docs/trackers/ledgers/bugs/files/2026-11-10-x/a.txt\n",
    );
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "attach"]);
    put(
        &fx,
        "docs/trackers/ledgers/bugs/.hidden/2026-11-10-x/b.txt",
        "local\n",
    );
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(!stdout.contains("problem:"), "{stdout}");
    assert!(
        !stdout.contains(".hidden/2026-11-10-x/b.txt: untracked"),
        "{stdout}"
    );
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let read = |rel: &str| {
        std::fs::read_to_string(fx.root.join(rel))
            .unwrap_or_else(|e| panic!("{rel}: {e}\n{stdout}\n{:#?}", tree_files(&fx)))
    };
    assert_eq!(
        read("docs/boxes/bugs/bugs/files/2026-11-10-x/a.txt"),
        "attached\n"
    );
    assert_eq!(
        read("docs/boxes/bugs/bugs/.hidden/2026-11-10-x/b.txt"),
        "local\n"
    );
    assert!(!fx.root.join("docs/trackers/ledgers/bugs").exists());
    assert_eq!(
        read("docs/attached.md"),
        "docs/boxes/bugs/bugs/files/2026-11-10-x/a.txt\n"
    );
    run_commit_line(&fx, &stdout);
    assert_eq!(
        git(
            &fx.root,
            &[
                "ls-files",
                "docs/boxes/bugs/bugs/files",
                "docs/boxes/bugs/bugs/.hidden"
            ]
        ),
        "docs/boxes/bugs/bugs/files/2026-11-10-x/a.txt"
    );
    assert_eq!(status_lines(&fx), Vec::<String>::new());
}

// mutation: print text under --json, or leave a list out of the object.
#[test]
fn migrate_json_carries_the_same_lists() {
    let fx = old_layout_repo();
    let out = boxed(&fx, &["--json", "migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    for key in [
        "moves", "readmes", "boxes", "verbs", "rewrites", "by_hand", "skipped", "problems",
        "summary",
    ] {
        assert!(v.get(key).is_some(), "{key}: {v}");
    }
    assert_eq!(v["moves"][0]["from"], "docs/trackers/ledgers/bugs");
    assert_eq!(v["moves"][0]["to"], "docs/boxes/bugs/bugs");
    assert_eq!(v["moves"][0]["files"], 4);
    assert_eq!(v["boxes"].as_array().unwrap().len(), 2);
    assert_eq!(v["applied"], false);
    // `--json` after the word is the call's too.
    let out = boxed(&fx, &["migrate", "--json"]);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&text(&out.stdout)).unwrap(),
        v
    );
}

// mutation: apply a plan that holds problems, or hide them from the dry run.
#[test]
fn problems_are_listed_by_the_dry_run_and_refuse_apply() {
    let fx = old_layout_repo();
    put(&fx, "docs/trackers/ledgers/bugs/sub/a.md", "x\n");
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "a subfolder"]);
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(
        stdout
            .lines()
            .any(|l| l.starts_with("problem: docs/trackers/ledgers/bugs/sub/a.md")),
        "{stdout}"
    );
    let before = tree_bytes(&fx);
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(stdout.starts_with("NOT DONE — "), "{stdout}");
    assert_eq!(tree_bytes(&fx), before, "nothing written");
}

// mutation: rewrite a non-UTF-8 file lossily, or say nothing of it.
#[test]
fn a_text_file_that_is_not_utf8_is_listed_by_hand_and_left() {
    let fx = old_layout_repo();
    let bytes = b"caf\xe9 docs/trackers/ledgers/bugs/2026-11-10-x.md\n".to_vec();
    std::fs::write(fx.root.join("docs/latin1.md"), &bytes).unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "latin1"]);
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert!(
        stdout
            .lines()
            .any(|l| l.starts_with("by hand docs/latin1.md: not UTF-8")),
        "{stdout}"
    );
    let out = boxed(&fx, &["migrate", "--apply"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    assert_eq!(
        std::fs::read(fx.root.join("docs/latin1.md")).unwrap(),
        bytes
    );
}

// mutation: skip the refresh in an opted-in checkout, or refresh one that has not opted in.
#[test]
fn an_opted_in_checkout_gets_its_derived_index_refreshed() {
    let fx = old_layout_repo();
    let out = boxed(&fx, &["migrate", "--apply"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    assert!(!text(&out.stdout).contains("derived index"));
    assert!(!fx.root.join(".codescout/derived.db").exists());

    let fx = old_layout_repo();
    put(&fx, ".gitignore", "/.codescout/derived.db*\n");
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "opt in"]);
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(
        stdout.lines().any(|l| l == "derived index: refreshed"),
        "{stdout}"
    );
    assert!(fx.root.join(".codescout/derived.db").is_file());
}

// mutation: drop the form, the default skip or the dry-run-first rule from the help.
#[test]
fn migrate_help_shows_the_mapping_form_and_the_rules() {
    let fx = old_layout_repo();
    for args in [&["migrate", "--help"][..], &["help", "migrate"][..]] {
        let out = boxed(&fx, args);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {stdout}");
        for want in [
            "\"boxes\"",
            "\"skip\"",
            ".codescout/audit/",
            "docs/research/data/",
            "dry run",
            "src/",
            "../other-repo/docs/trackers/",
        ] {
            assert!(stdout.contains(want), "{args:?}: {want:?}\n{stdout}");
        }
    }
}

// mutation: write the mapping when it fails to parse, or exit 0.
#[test]
fn a_mapping_that_does_not_parse_lists_every_problem_and_writes_nothing() {
    let fx = old_layout_repo();
    let path = fx.state.path().join("bad.json");
    std::fs::write(&path, "{\"boxes\": {\"Q\": [], \"b\": [\"x\", \"x\"]}}").unwrap();
    let before = tree_bytes(&fx);
    let out = boxed(
        &fx,
        &["migrate", "--mapping", path.to_str().unwrap(), "--apply"],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(stdout.contains("\"Q\""), "{stdout}");
    assert!(stdout.contains("listed 2 times"), "{stdout}");
    assert_eq!(tree_bytes(&fx), before);
}

// mutation: let a reserved box name or a collection the mapping invents through to the apply.
#[test]
fn a_mapping_with_a_reserved_box_or_a_missing_collection_is_refused_with_every_problem() {
    let fx = old_layout_repo();
    let path = fx.state.path().join("reserved.json");
    std::fs::write(
        &path,
        "{\"boxes\": {\"migrate\": [\"bugs\"], \"new\": [\"recon\"], \"quality\": [\"nope\"]}}",
    )
    .unwrap();
    let want = [
        "the box name \"migrate\" is reserved",
        "the box name \"new\" is reserved",
        "the mapping puts nope in quality, and no collection nope exists",
    ];
    let out = boxed(&fx, &["migrate", "--mapping", path.to_str().unwrap()]);
    let stdout = text(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the dry run lists them: {stdout}"
    );
    for w in want {
        assert!(
            stdout
                .lines()
                .any(|l| l.starts_with("problem: ") && l.contains(w)),
            "{w}: {stdout}"
        );
    }
    let before = tree_bytes(&fx);
    let out = boxed(
        &fx,
        &["migrate", "--mapping", path.to_str().unwrap(), "--apply"],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(
        stdout.starts_with("NOT DONE — the plan holds 3 problem(s)"),
        "{stdout}"
    );
    for w in want {
        assert!(stdout.contains(w), "{w}: {stdout}");
    }
    assert_eq!(tree_bytes(&fx), before, "nothing written");
}

/// Set the permission bits of `path`.
fn set_mode(path: &std::path::Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// Whether a folder made read-only still takes a new file (the superuser's case): then a read-only
/// folder cannot stop a run.
fn read_only_is_ignored(dir: &std::path::Path) -> bool {
    let probe = dir.join(".probe");
    let ignored = std::fs::write(&probe, "").is_ok();
    let _ = std::fs::remove_file(&probe);
    ignored
}

/// [`old_layout_repo`] with an untracked state folder for `bugs`.
fn old_layout_repo_with_state() -> Fixture {
    let fx = old_layout_repo();
    put(&fx, ".codescout/box/state/bugs/s.json", "{}\n");
    fx
}

/// The tree of `HEAD`, every file with its bytes, and the status lines.
type Migrated = (String, Vec<(String, Vec<u8>)>, Vec<String>);

/// What a migration leaves once its commit line ran.
fn migrated(fx: &Fixture) -> Migrated {
    (
        git(&fx.root, &["rev-parse", "HEAD^{tree}"]),
        tree_bytes(fx),
        status_lines(fx),
    )
}

// A run that fails after a stage (a read-only folder stops it) is finished by `--apply` run again
// through the CLI and its guard, and the end, once the printed commit line ran, is the end of one
// whole run: the same `HEAD` tree, the same files with the same bytes, the same status.
// Stops: after the texts (the scripts folder refuses the staging folder), inside the verb folders
// (the scripts folder staged, the state folder refused), and inside the collection folders (the
// lifecycle folder refuses the folder move, after the archived entries moved up inside the old
// folder).
// mutation: count the files the stopped run wrote as uncommitted changes of someone else, leave a
// path the first run moved out of the rerun's commit line, or move the folder before its archived
// entries.
#[test]
fn a_stopped_apply_is_finished_by_a_rerun_through_the_cli() {
    let whole = old_layout_repo_with_state();
    let out = boxed(&whole, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    run_commit_line(&whole, &stdout);
    let want = migrated(&whole);

    for (stop, folder) in [
        ("texts", ".codescout/box/scripts"),
        ("verbs", ".codescout/box/state"),
        ("folders", "docs/trackers/ledgers"),
    ] {
        let fx = old_layout_repo_with_state();
        let dir = fx.root.join(folder);
        set_mode(&dir, 0o555);
        if read_only_is_ignored(&dir) {
            set_mode(&dir, 0o755);
            eprintln!("skipped: a read-only folder does not stop this user");
            return;
        }
        let out = boxed(&fx, &["migrate", "--apply"]);
        set_mode(&dir, 0o755);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{stop}: {stdout}");
        assert!(stdout.starts_with("failed: "), "{stop}: {stdout}");
        assert!(
            stdout.contains("run codescout box migrate --apply again"),
            "{stop}: {stdout}"
        );
        match stop {
            "verbs" => assert!(
                fx.root
                    .join(".codescout/box/scripts/.migrating/bugs/bugs/scripts/dupes.py")
                    .is_file(),
                "the scripts folder is staged"
            ),
            "folders" => {
                assert!(
                    fx.root
                        .join("docs/trackers/ledgers/bugs/2026-11-01-old.md")
                        .is_file(),
                    "the archived entry moved up before the folder"
                );
                assert!(!fx.root.join("docs/trackers/ledgers/bugs/archive").exists());
            }
            _ => {}
        }
        let out = boxed(&fx, &["migrate", "--apply"]);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{stop} rerun: {stdout}");
        run_commit_line(&fx, &stdout);
        assert_eq!(migrated(&fx), want, "{stop}");
        let out = boxed(&fx, &["migrate"]);
        assert_eq!(
            text(&out.stdout).lines().last(),
            Some("nothing to migrate"),
            "{stop}"
        );
    }
}

/// Where a stopped `--apply` keeps its record: in the checkout's own git folder.
fn progress_record(fx: &Fixture) -> std::path::PathBuf {
    let rel = git(
        &fx.root,
        &["rev-parse", "--git-path", "codescout-migrate.progress"],
    );
    fx.root.join(rel.trim())
}

// A stopped run's record lives in the git folder, out of every commit and every `git status`. A
// rerun exempts only what the stopped run recorded: a file the rerun would rewrite that someone
// edited after the stop holds a change that is not the migration's, and the guard refuses it.
// mutation: exempt every dirty path on a rerun, or keep the record in the work tree.
#[test]
fn a_rerun_refuses_a_foreign_change_the_stopped_run_did_not_record() {
    let fx = old_layout_repo_with_state();
    put(&fx, "docs/other.md", "No citation yet.\n");
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "other"]);
    let dir = fx.root.join(".codescout/box/scripts");
    set_mode(&dir, 0o555);
    if read_only_is_ignored(&dir) {
        set_mode(&dir, 0o755);
        eprintln!("skipped: a read-only folder does not stop this user");
        return;
    }
    let out = boxed(&fx, &["migrate", "--apply"]);
    set_mode(&dir, 0o755);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stdout));
    assert!(
        progress_record(&fx).is_file(),
        "the stopped run left its record"
    );
    assert!(
        !status_lines(&fx).iter().any(|l| l.contains("progress")),
        "{:#?}",
        status_lines(&fx)
    );
    // After the stop, someone cites an old path in a file the stopped run did not write.
    put(
        &fx,
        "docs/other.md",
        "Now it cites docs/trackers/ledgers/bugs/2026-11-10-x.md\n",
    );
    let before = tree_bytes(&fx);
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(
        stdout.starts_with(
            "NOT DONE — 1 path(s) this run writes hold uncommitted changes: docs/other.md;"
        ),
        "{stdout}"
    );
    assert_eq!(tree_bytes(&fx), before, "nothing written");
    // Once that change is undone, the rerun finishes what the stopped run began.
    git(&fx.root, &["checkout", "--", "docs/other.md"]);
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(!progress_record(&fx).exists(), "a run that ends removes it");
    run_commit_line(&fx, &stdout);
    assert_eq!(status_lines(&fx), Vec::<String>::new());
}

// A record that cannot be read, or that a run at another HEAD left, is refused in one line that
// names it: the guard must not exempt paths on a record it cannot trust, and must not ignore it.
// mutation: read an unreadable record as no record, or take a record from another HEAD.
#[test]
fn a_record_that_cannot_be_read_or_belongs_to_another_head_is_refused() {
    for (record, want) in [
        (
            "not json".to_string(),
            "cannot be read".to_string(),
        ),
        (
            r#"{"head":"0123456789abcdef0123456789abcdef01234567","touched":{"files":["docs/notes.md"],"dirs":[]}}"#
                .to_string(),
            "belongs to HEAD 0123456789ab".to_string(),
        ),
    ] {
        let fx = old_layout_repo();
        let path = progress_record(&fx);
        std::fs::write(&path, &record).unwrap();
        let before = tree_bytes(&fx);
        let out = boxed(&fx, &["migrate", "--apply"]);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{stdout}");
        assert_eq!(stdout.lines().count(), 1, "{stdout}");
        assert!(
            stdout.starts_with("NOT DONE — the record of a stopped migrate run, .git/codescout-migrate.progress, "),
            "{stdout}"
        );
        assert!(stdout.contains(&want), "{want}: {stdout}");
        assert!(stdout.contains("remove it"), "{stdout}");
        assert_eq!(tree_bytes(&fx), before, "nothing written");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), record, "kept");
    }
}

// The state a stop between a folder move and the move of its archived entries left when the folder
// moved first: the entries sit in `archive/` under a box, where no loader reads them. A run moves
// them up.
// mutation: say `nothing to migrate` over a leftover `archive/` folder of a box.
#[test]
fn an_entry_left_in_an_archive_folder_of_a_box_is_moved_up() {
    let fx = old_layout_repo();
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    run_commit_line(&fx, &stdout);
    std::fs::create_dir_all(fx.root.join("docs/boxes/bugs/bugs/archive")).unwrap();
    git(
        &fx.root,
        &[
            "mv",
            "docs/boxes/bugs/bugs/2026-11-01-old.md",
            "docs/boxes/bugs/bugs/archive/2026-11-01-old.md",
        ],
    );
    git(&fx.root, &["commit", "-q", "-m", "a stop"]);

    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(
        stdout
            .lines()
            .any(|l| l == "move docs/boxes/bugs/bugs/archive -> docs/boxes/bugs/bugs (1 file(s))"),
        "{stdout}"
    );
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(fx
        .root
        .join("docs/boxes/bugs/bugs/2026-11-01-old.md")
        .is_file());
    assert!(!fx.root.join("docs/boxes/bugs/bugs/archive").exists());
    run_commit_line(&fx, &stdout);
    assert_eq!(status_lines(&fx), Vec::<String>::new());
    let out = boxed(&fx, &["migrate"]);
    assert_eq!(text(&out.stdout).lines().last(), Some("nothing to migrate"));
}

// After the migration a file that is not UTF-8 still cites an old path: the run has nothing to
// move, and says so after the by-hand line, which it does not hide.
// mutation: print `nothing to migrate` alone while a by-hand item stands.
#[test]
fn nothing_to_migrate_still_prints_the_by_hand_items() {
    let fx = old_layout_repo();
    let out = boxed(&fx, &["migrate", "--apply"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    run_commit_line(&fx, &stdout);
    std::fs::write(
        fx.root.join("docs/latin1.md"),
        b"caf\xe9 docs/trackers/ledgers/bugs/2026-11-10-x.md\n",
    )
    .unwrap();
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "latin1"]);
    let out = boxed(&fx, &["migrate"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("by hand docs/latin1.md: not UTF-8")),
        "{stdout}"
    );
    assert_eq!(
        lines.last(),
        Some(&"nothing to migrate except the 1 by-hand item(s) above"),
        "{stdout}"
    );
}

/// The first write of a repository that has not opted in, a key-less `add` and a `box new`: one call
/// succeeds, adds the opt-in line and puts `.gitignore` in its commit lines, and git lists no lock
/// file, with no server ever started there. The commits it prints leave a clean checkout. A repository
/// that ignores the index only through `.git/info/exclude` gets the line too: that is no opt-in.
// mutation: drop `ignore_local_files` from `write_lock::take_at`, `add_opt_in` from `make_box`, or the
// checkout's `.gitignore` from `guard::opted_in`.
#[test]
fn the_first_write_of_a_repository_opts_it_in_and_leaves_no_lock_file_untracked() {
    let new = ["new", "adr", "knowledge/adr", "--title", "ADR"];
    for (args, through_exclude) in [
        (&FIRST_ADD[..], false),
        (&FIRST_ADD[..], true),
        (&new, false),
        (&new, true),
    ] {
        let fx = fresh_repository(false);
        git(&fx.root, &["config", "user.name", "t"]);
        git(&fx.root, &["config", "user.email", "t@example.com"]);
        let exclude = fx.root.join(".git/info/exclude");
        std::fs::create_dir_all(exclude.parent().unwrap()).unwrap();
        let line = "/.codescout/derived.db*\n";
        std::fs::write(&exclude, if through_exclude { line } else { "" }).unwrap();

        let out = boxed(&fx, args);
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
        assert!(
            shown.contains("added the line /.codescout/derived.db* to .gitignore"),
            "{shown}"
        );
        assert_eq!(
            std::fs::read_to_string(fx.root.join(".gitignore")).unwrap(),
            "target/\n/.codescout/derived.db*\n.hidden/\n",
            "{shown}"
        );
        let status = git(&fx.root, &["status", "--porcelain", "-uall"]);
        assert!(status.contains("M .gitignore"), "{status}");
        assert!(!status.contains(".lock"), "{status}");

        // What the call wrote is read back before any commit.
        let read = boxed(&fx, &["runtime/runtime", "list"]);
        assert_eq!(read.status.code(), Some(0), "{}", text(&read.stdout));

        let commits: Vec<&str> = shown
            .lines()
            .filter_map(|l| {
                let l = l
                    .trim_start_matches("skeleton: ")
                    .trim_start_matches("commit it:")
                    .trim();
                l.starts_with("git ").then_some(l)
            })
            .collect();
        assert!(commits.iter().any(|l| l.contains(" .gitignore")), "{shown}");
        for line in &commits {
            let ran = Command::new("sh")
                .args(["-c", line])
                .current_dir(&fx.root)
                .output()
                .unwrap();
            assert!(ran.status.success(), "{line}: {}", text(&ran.stderr));
        }
        let left = git(&fx.root, &["status", "--porcelain", "-uall"]);
        assert!(
            left.lines()
                .all(|l| l.starts_with("?? docs/boxes/runtime/runtime/2")),
            "only the entry is left to commit: {left}"
        );
    }
}

/// A project that turns file writes off refuses the first `box new` before it takes the lock: no opt-in
/// line, no copy of the template's scripts and no lock file.
// mutation: drop `refuse_when_writes_are_off` from `lock_the_make`.
#[test]
fn a_box_new_with_file_writes_off_writes_nothing() {
    for with_gitignore in [false, true] {
        let fx = bare_repo_fixture();
        put(
            &fx,
            ".codescout/project.toml",
            "[project]\nname = \"t\"\n[security]\nfile_write_enabled = false\n",
        );
        if with_gitignore {
            put(&fx, ".gitignore", "target/");
        }
        git(&fx.root, &["add", "-A", "-f"]);
        git(&fx.root, &["commit", "-q", "-m", "init"]);
        let (_tmp, bundle) = recon_bundle();
        let before = porcelain_without_the_lock(&fx);

        let out = new_recon(&fx, &bundle);

        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{shown}");
        assert!(shown.starts_with("NOT DONE — "), "{shown}");
        assert!(!fx.root.join("docs/boxes").exists(), "{shown}");
        assert!(scripts_folders(&fx).is_empty(), "{shown}");
        assert_eq!(porcelain_without_the_lock(&fx), before, "nothing changed");
        assert!(!fx.root.join(".codescout/write.lock").exists(), "{shown}");
        assert_eq!(
            std::fs::read_to_string(fx.root.join(".gitignore")).ok(),
            with_gitignore.then(|| "target/".to_string())
        );
    }
}

/// A checkout that loses the opt-in line after the first write (a switch to a branch without it): the
/// derived index that is there is still no untracked file.
// mutation: drop `.codescout/derived.db*` from `IGNORED_AT_ACTIVATION`.
#[test]
fn an_index_whose_opt_in_line_is_gone_is_no_untracked_file() {
    let fx = fresh_repository(false);
    let out = boxed(&fx, &FIRST_ADD);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    assert!(fx.root.join(".codescout/derived.db").exists());
    git(&fx.root, &["checkout", "-q", "--", ".gitignore"]);
    let status = git(&fx.root, &["status", "--porcelain", "-uall"]);
    assert!(!status.contains("derived.db"), "{status}");
}

/// A `.gitignore` that takes no write: the refusal names the line, and no lock file is left.
// mutation: drop the `open` from `can_opt_in`.
#[cfg(unix)]
#[test]
fn a_read_only_gitignore_refuses_the_first_make_and_leaves_no_lock_file() {
    use std::os::unix::fs::PermissionsExt;
    // Root ignores file modes, so the write would succeed.
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let fx = fresh_repository(false);
    let ignore = fx.root.join(".gitignore");
    std::fs::set_permissions(&ignore, std::fs::Permissions::from_mode(0o444)).unwrap();
    let out = boxed(&fx, &["new", "adr", "knowledge/adr", "--title", "ADR"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(shown.contains("/.codescout/derived.db*"), "{shown}");
    assert!(!fx.root.join(".codescout/write.lock").exists(), "{shown}");
}

/// A title with a control character is refused before anything is written, as `codescout call doc` does.
// mutation: drop the `find_control_escape` check from `make_box`.
#[test]
fn a_box_new_with_a_control_character_in_its_title_writes_nothing() {
    let fx = fresh_repository(false);
    let title = "a\u{1b}[31mb";
    let out = boxed(&fx, &["new", "adr", "knowledge/adr", "--title", title]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(shown.contains("`/title` holds"), "{shown}");
    assert!(!shown.contains('\u{1b}'), "{shown:?}");
    assert_eq!(git(&fx.root, &["status", "--porcelain", "-uall"]), "");
}

/// A tab in the text of a template is the template's own, and is no typing slip of the caller.
// mutation: check the whole door input in `make_box`, the body of the template with it.
#[test]
fn a_template_whose_text_holds_a_tab_makes_its_box() {
    let fx = fresh_repository(false);
    let (_tmp, bundle) = recon_bundle();
    let readme = bundle.join("readme.md");
    let mut held = std::fs::read_to_string(&readme).unwrap();
    held.push_str("\n\tmake all\n");
    std::fs::write(&readme, held).unwrap();
    let out = new_recon(&fx, &bundle);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let made = std::fs::read_to_string(fx.root.join("docs/boxes/recon/recon/readme.md")).unwrap();
    assert!(made.contains("\tmake all"), "{made}");
}

/// Hold the lock file `name` of the repository, as another process that writes there does.
fn hold_lock(fx: &Fixture, name: &str) -> std::fs::File {
    use fs4::fs_std::FileExt;
    let dir = fx.root.join(".codescout");
    std::fs::create_dir_all(&dir).unwrap();
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(name))
        .unwrap();
    file.lock_exclusive().unwrap();
    file
}

/// A first write that waits in vain for a lock is refused and leaves nothing: no opt-in line, no box
/// and no derived index in `git status`. The project lock refuses the make before the line, the
/// checkout lock after it: at the box readme, or at the collection when the box has a readme.
// mutation: drop an `undo` of the opt-in line from `make_box`; or add the line before the lock.
#[test]
fn a_first_write_that_gets_no_lock_leaves_nothing() {
    let new = ["new", "adr", "knowledge/adr", "--title", "ADR"];
    for (lock, args, box_there, ignore) in [
        ("write.lock", &new[..], false, Some("target/\n")),
        ("write.lock", &FIRST_ADD[..], false, Some("target/\n")),
        ("checkout.lock", &new, false, Some("target/\n")),
        ("checkout.lock", &new, false, None),
        ("checkout.lock", &new, true, Some("target/\n")),
        ("checkout.lock", &FIRST_ADD, false, Some("target/\n")),
    ] {
        let case = format!("{lock} {args:?} box_there={box_there} ignore={ignore:?}");
        let fx = fresh_repository(false);
        if ignore.is_none() {
            std::fs::remove_file(fx.root.join(".gitignore")).unwrap();
        }
        put(
            &fx,
            ".codescout/project.toml",
            "[project]\nname = \"t\"\n[security]\nwrite_lock_timeout_secs = 1\n",
        );
        if box_there {
            put(
                &fx,
                "docs/boxes/knowledge/readme.md",
                "---\nkind: box\ntitle: Knowledge\n---\n# Knowledge\n",
            );
        }
        git(&fx.root, &["add", "-A"]);
        git(&fx.root, &["commit", "-q", "-m", "project"]);
        let _held = hold_lock(&fx, lock);
        let read = || std::fs::read_to_string(fx.root.join(".gitignore")).ok();
        let out = std::thread::scope(|s| {
            let run = s.spawn(|| boxed(&fx, args));
            while !run.is_finished() {
                // Another make may hold the lock, and rest on the line that this one would take out.
                if lock == "write.lock" {
                    assert_eq!(read().as_deref(), ignore, "{case}: changed while it waits");
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            run.join().unwrap()
        });
        let shown = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{case}: {shown}");
        assert_eq!(read().as_deref(), ignore, "{case}: {shown}");
        let status = git(&fx.root, &["status", "--porcelain", "-uall"]);
        let mine: Vec<&str> = status
            .lines()
            // The holder is no codescout here, so nobody put its lock file in `info/exclude`.
            .filter(|l| !l.ends_with(&format!(".codescout/{lock}")))
            .collect();
        assert!(mine.is_empty(), "{case}: {mine:?}");
    }
}

/// First writes at the same time: one wins, and the others do not take away the opt-in line that its
/// box rests on. The line is there once, and git lists no local file. The order of the runs is chance:
/// [`a_first_write_that_gets_no_lock_leaves_nothing`] pins that a make that waits adds no line.
#[test]
fn first_writes_at_once_leave_the_opt_in_line_once() {
    let new = ["new", "adr", "knowledge/adr", "--title", "ADR"];
    for args in [&new[..], &FIRST_ADD[..]] {
        for round in 0..4 {
            let fx = fresh_repository(false);
            std::fs::write(fx.root.join(".gitignore"), ".hidden/\n").unwrap();
            git(&fx.root, &["commit", "-q", "-am", "hidden"]);
            let outs: Vec<_> = std::thread::scope(|s| {
                let runs: Vec<_> = (0..3).map(|_| s.spawn(|| boxed(&fx, args))).collect();
                runs.into_iter().map(|r| r.join().unwrap()).collect()
            });
            let shown: Vec<String> = outs.iter().map(|o| text(&o.stdout)).collect();
            assert!(
                outs.iter().any(|o| o.status.code() == Some(0)),
                "round {round}: {shown:?}"
            );
            assert_eq!(
                std::fs::read_to_string(fx.root.join(".gitignore")).unwrap(),
                ".hidden/\n/.codescout/derived.db*\n",
                "round {round}: {shown:?}"
            );
            let status = git(&fx.root, &["status", "--porcelain", "-uall"]);
            assert!(
                !status.contains(".lock") && !status.contains("derived.db"),
                "round {round}: {status}"
            );
        }
    }
}

/// An opt-in line that stands in the checkout and has no commit (the user added it as a refusal said,
/// or onboarding did): the commit lines of the first box take `.gitignore`, and a note says why.
// mutation: drop the `opt_in_is_uncommitted` arm of `gitignore_lines`.
#[test]
fn an_uncommitted_opt_in_line_goes_into_the_commit_of_the_first_box() {
    let fx = fresh_repository(false);
    std::fs::write(fx.root.join(".gitignore"), ".hidden/\n").unwrap();
    git(&fx.root, &["commit", "-q", "-am", "hidden"]);
    let ignore = ".hidden/\n/.codescout/derived.db*\n";
    std::fs::write(fx.root.join(".gitignore"), ignore).unwrap();
    let out = boxed(&fx, &["new", "adr", "knowledge/adr", "--title", "ADR"]);
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{shown}{}", text(&out.stderr));
    assert!(
        shown.contains("no commit has the line /.codescout/derived.db*")
            && !shown.contains("warning:"),
        "{shown}"
    );
    let add = shown.lines().find(|l| l.starts_with("commit it:"));
    assert!(add.is_some_and(|l| l.ends_with(" .gitignore")), "{shown}");
    assert_eq!(
        std::fs::read_to_string(fx.root.join(".gitignore")).unwrap(),
        ignore
    );
}

/// A make that fails after it wrote the box readme (here the folder of the collection takes no file)
/// keeps the opt-in line, which the readme needs. The answer says so in the reason, and never lists
/// `.gitignore` among the files to remove.
#[cfg(unix)]
#[test]
fn a_make_that_fails_after_the_box_readme_keeps_the_opt_in_line_and_says_so() {
    use std::os::unix::fs::PermissionsExt;
    // Root ignores file modes, so the write would succeed.
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let fx = fresh_repository(false);
    let folder = fx.root.join("docs/boxes/knowledge/adr");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
    let out = boxed(&fx, &["new", "adr", "knowledge/adr", "--title", "ADR"]);
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{shown}{}", text(&out.stderr));
    assert!(
        shown.contains("added the line /.codescout/derived.db* to .gitignore"),
        "{shown}"
    );
    assert!(!shown.contains("nothing was written"), "{shown}");
    let wrote = shown.lines().find(|l| l.starts_with("wrote: ")).unwrap();
    assert!(!wrote.contains(".gitignore"), "{shown}");
    assert!(std::fs::read_to_string(fx.root.join(".gitignore"))
        .unwrap()
        .contains("/.codescout/derived.db*"));
}

// ---- the `ref` field -------------------------------------------------------------------------

/// The collection `work/cases`; [`ref_collections`] gives it one entry, `2026-11-01-a`.
const REF_CASES: &str = "---\ntitle: Cases\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nBody.\n";
/// The collection `work/runs`, whose field `case` is a `ref` to `cases`.
const REF_RUNS: &str = "---\ntitle: Runs\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nfields:\n  case: {type: ref, to: cases}\n---\nBody.\n";

/// `work/cases` with its entries `2026-11-01-a` and `2026-11-02-b`, and `work/runs`, committed in a
/// repository with an identity.
fn ref_collections(fx: &Fixture) {
    opt_in(fx);
    identity_repo(fx);
    collection_at(fx, "work/cases", REF_CASES);
    for (name, title) in [("2026-11-01-a", "A"), ("2026-11-02-b", "B")] {
        std::fs::write(
            fx.root.join(format!("docs/boxes/work/cases/{name}.md")),
            format!("---\nentry_kind: f\ntitle: {title}\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\n"),
        )
        .unwrap();
    }
    collection_at(fx, "work/runs", REF_RUNS);
    commit_all(fx);
}

// mutation: drop the ref gate from `entry_mode`, or let the command line word the refusal apart
// from the memory route (`memory_box_set_refuses_an_unfit_ref_with_the_same_text`).
#[test]
fn the_real_binary_refuses_a_ref_that_names_no_entry() {
    let fx = fixture();
    ref_collections(&fx);

    let out = boxed_stdin(
        &fx,
        &["runs", "add"],
        r#"{"entry_kind":"f","title":"Run one","body":"Ran.\n","fields":{"case":"2026-11-09-nope"}}"#,
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}{}", text(&out.stderr));
    assert_eq!(
        stdout.lines().next(),
        Some(
            "NOT DONE — case: \"2026-11-09-nope\" is no entry of collection cases; give the key of an entry of cases, as `codescout box cases list` shows it"
        ),
        "the field, the value and the target collection: {stdout}"
    );
    assert!(entry_files(&fx, "work/runs").is_empty(), "{stdout}");
    assert_eq!(git(&fx.root, &["status", "--porcelain", "--", "docs"]), "");

    // The key of an entry of `cases` files it.
    let out = boxed_stdin(
        &fx,
        &["runs", "add"],
        r#"{"entry_kind":"f","title":"Run one","body":"Ran.\n","fields":{"case":"2026-11-01-a"}}"#,
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert_eq!(entry_files(&fx, "work/runs").len(), 1, "{stdout}");
}

// mutation: leave `understood` out of the text or the `--json` answer of `add` or `edit`, or print
// it for a bare key.
#[test]
fn the_real_binary_says_which_ref_it_read_as_a_bare_key() {
    let fx = fixture();
    ref_collections(&fx);
    let add_input = |title: &str, case: &str| {
        format!(
            r#"{{"entry_kind":"f","title":"{title}","body":"Ran.\n","fields":{{"case":"{case}"}}}}"#
        )
    };
    let json_of = |out: &Output| -> serde_json::Value {
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
        serde_json::from_str(stdout.trim()).unwrap_or_else(|e| panic!("{e}: {stdout}"))
    };

    // A bare key: no `understood`, in text or in `--json`.
    let out = boxed_stdin(&fx, &["runs", "add"], &add_input("Run one", "2026-11-01-a"));
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert!(!stdout.contains("understood"), "{stdout}");
    let one = stdout.lines().next().unwrap().to_string();
    let v = json_of(&boxed_stdin(
        &fx,
        &["--json", "runs", "add"],
        &add_input("Run two", "2026-11-01-a"),
    ));
    assert!(v.get("understood").is_none(), "{v}");

    // A wrapped key: one line in text, the array in `--json`.
    let out = boxed_stdin(
        &fx,
        &["runs", "add"],
        &add_input("Run three", "[[2026-11-01-a]]"),
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert!(
        stdout
            .lines()
            .any(|l| l == "understood: case: [[2026-11-01-a]] read as 2026-11-01-a"),
        "{stdout}"
    );
    let v = json_of(&boxed_stdin(
        &fx,
        &["--json", "runs", "add"],
        &add_input("Run four", "[[2026-11-01-a]]"),
    ));
    assert_eq!(
        v["understood"],
        serde_json::json!(["case: [[2026-11-01-a]] read as 2026-11-01-a"]),
        "{v}"
    );

    // `edit` says it the same way.
    let out = boxed(
        &fx,
        &[
            "runs",
            "edit",
            &one,
            r#"{"fields":{"case":"[[2026-11-02-b]]"}}"#,
        ],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert!(
        stdout
            .lines()
            .any(|l| l == "understood: case: [[2026-11-02-b]] read as 2026-11-02-b"),
        "{stdout}"
    );
    let v = json_of(&boxed(
        &fx,
        &[
            "--json",
            "runs",
            "edit",
            &one,
            r#"{"fields":{"case":"[[2026-11-01-a]]"}}"#,
        ],
    ));
    assert_eq!(
        v["understood"],
        serde_json::json!(["case: [[2026-11-01-a]] read as 2026-11-01-a"]),
        "{v}"
    );
}

/// [`LESSONS`] with a `ref` field whose `to` names no collection.
const LESSONS_WITH_REF: &str = "---\ntitle: Lessons\ncommit: new-entries\nlifetime: ledger\nentry_kinds: [lesson]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nfields:\n  case: {type: ref, to: nowhere}\n---\nBody.\n";

// mutation: run the ref gate on the `ref` fields the readme declares rather than on the ones a
// write sets.
#[test]
fn promote_into_a_collection_with_ref_fields_is_not_gated() {
    let fx = fixture();
    opt_in(&fx);
    promote_boxes(&fx);
    std::fs::write(
        fx.root.join("docs/boxes/lessons/lessons/readme.md"),
        LESSONS_WITH_REF,
    )
    .unwrap();
    commit_all(&fx);

    let out = boxed(
        &fx,
        &[
            "notes",
            "promote",
            "cache rule",
            "--to",
            "lessons",
            "--title",
            "Cache lesson",
        ],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let target = stdout.lines().next().unwrap();
    assert!(
        fx.root
            .join(format!("docs/boxes/lessons/lessons/{target}.md"))
            .is_file(),
        "{stdout}"
    );
}

// ---- natural verbs of a typed collection ---------------------------------------------------------

const TYPED_BUGS: &str = "---\ntitle: Bugs\nlifetime: ledger\ntype: bug\n---\nBody.\n";
const TYPED_TASKS: &str = "---\ntitle: Tasks\nlifetime: ledger\ntype: task\n---\nBody.\n";
const BUGS_AND_TASKS: &str =
    "---\ntitle: Mixed\nlifetime: ledger\ntypes: [bug, task]\n---\nBody.\n";
const TASKS_AND_LAWS: &str =
    "---\ntitle: Mixed\nlifetime: ledger\ntypes: [task, law]\n---\nBody.\n";

/// A committed checkout with the one collection `work/items` of `readme`.
fn typed_ledger(readme: &str) -> Fixture {
    let fx = fixture();
    collection_at(&fx, "work/items", readme);
    opt_in(&fx);
    fx
}

/// `codescout box work/items <args>`, which succeeds; its stdout.
fn done(fx: &Fixture, args: &[&str]) -> String {
    let out = boxed(fx, &[&["work/items"], args].concat());
    let stdout = text(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {stdout}{}",
        text(&out.stderr)
    );
    stdout
}

/// `codescout box work/items <args>`, which is refused and leaves the entry `key` as it was; its
/// stdout.
fn refused_unchanged(fx: &Fixture, key: &str, args: &[&str]) -> String {
    let before = item_text(fx, key);
    let out = boxed(fx, &[&["work/items"], args].concat());
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{args:?}: {stdout}");
    assert!(stdout.starts_with("NOT DONE — "), "{args:?}: {stdout}");
    assert_eq!(item_text(fx, key), before, "{args:?} wrote: {stdout}");
    stdout
}

/// File an entry of `kind` with `body` and the further flags `more`; its key.
fn file_item(fx: &Fixture, kind: &str, title: &str, body: &str, more: &[&str]) -> String {
    let file = body_file(fx, body);
    let args = [
        &[
            "add", "--kind", kind, "--title", title, "--text", "body", &file,
        ],
        more,
    ]
    .concat();
    done(fx, &args).lines().next().unwrap().to_string()
}

fn item_text(fx: &Fixture, key: &str) -> String {
    std::fs::read_to_string(fx.root.join(format!("docs/boxes/work/items/{key}.md"))).unwrap()
}

/// Whether the frontmatter of the entry `key` has the line `status: <status>`.
fn has_status(fx: &Fixture, key: &str, status: &str) -> bool {
    let line = format!("status: {status}");
    item_text(fx, key).lines().any(|l| l == line)
}

// A typed readme that also carries `statuses` cannot be loaded; the root `check` must say so instead
// of reporting no findings.
// mutation: the root check skips a collection readme that fails to load.
#[test]
fn check_reports_a_typed_collection_readme_that_cannot_be_loaded() {
    let fx = fixture();
    opt_in(&fx);
    runtime_box(&fx, &[]);
    collection_at(
        &fx,
        "work/items",
        "---\ntitle: Bugs\nlifetime: ledger\ntype: bug\nstatuses: {open: open, promoted: terminal}\n---\nBody.\n",
    );
    commit_all(&fx);
    // The collection's own check refuses and names the problem (exit 2).
    let own = boxed(&fx, &["work/items", "check"]);
    let shown = text(&own.stdout);
    assert_eq!(own.status.code(), Some(2), "{shown}");
    assert!(shown.contains("`statuses` belongs to the type"), "{shown}");
    // The root check, which walks every collection, must name it too (exit 1: a finding).
    let root = boxed(&fx, &["check"]);
    let shown = text(&root.stdout);
    assert!(
        shown.contains("work/items") && shown.contains("`statuses` belongs to the type"),
        "{shown}"
    );
    assert_eq!(root.status.code(), Some(1), "{shown}");
}

// A typed readme takes its statuses from the type and refuses a `statuses` key, so the refusal of
// `promote` must not tell the agent to add a `promoted: terminal` line to it.
// mutation: `source_of` hints `promoted: terminal` for every source box, a typed one included.
#[test]
fn promote_out_of_a_typed_collection_does_not_advise_a_statuses_line() {
    let fx = typed_ledger(TYPED_BUGS);
    collection_at(&fx, "work/target", LESSONS);
    commit_all(&fx);
    let key = file_item(&fx, "bug", "Typed bug", "body\n", &["--severity", "low"]);
    let before = item_text(&fx, &key);
    let out = boxed(&fx, &["work/items", "promote", &key, "--to", "work/target"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(
        stdout.starts_with(
            "NOT DONE — box `work/items` takes its statuses from the type bug, which has no \
             `promoted` status, so an entry cannot be promoted out of it"
        ),
        "{stdout}"
    );
    assert!(!stdout.contains("promoted: terminal"), "{stdout}");
    assert!(stdout.contains("with `add`"), "{stdout}");
    assert!(stdout.contains("fixed"), "{stdout}");
    assert_eq!(item_text(&fx, &key), before, "the refusal wrote: {stdout}");
}

// `-` is stdin everywhere in the box CLI, so an agent that wants the text of `now` from stdin writes
// it as the lone word `-` or as `--text -`; neither is the text `-`, and neither is a refusal.
// mutation: `rewrite_flags` reads the lone word `-` of `now` as the text `-`.
#[test]
fn now_reads_a_lone_dash_as_its_text_on_stdin() {
    let fx = typed_ledger(TYPED_BUGS);
    let key = file_item(&fx, "bug", "Now target", "body\n", &["--severity", "low"]);
    for (form, said) in [
        (vec!["now", &key, "-"], "First step.\n"),
        (vec!["now", &key, "--text", "-"], "Second step.\n"),
    ] {
        let args = [&["work/items"][..], &form[..]].concat();
        let out = boxed_stdin(&fx, &args, said);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{form:?}: {stdout}");
        let entry = item_text(&fx, &key);
        assert!(entry.contains(said.trim_end()), "{form:?}: {entry}");
        assert!(!entry.contains("\n-\n"), "{form:?}: {entry}");
    }
}

// A repeated `--old/--new` pair is applied, in order, as the `edits[]` of `edit_file` are: one call
// that names two edits must not land only the last.
// mutation: `rewrite_flags` keeps the last of a repeated `--old` and `--new` (`take_last`).
#[test]
fn edit_applies_every_old_new_pair_in_order() {
    let fx = typed_ledger(TYPED_BUGS);
    let key = file_item(
        &fx,
        "bug",
        "Two edits",
        "**When:** a\n\n**Holds:** b\n",
        &["--severity", "low"],
    );
    done(
        &fx,
        &[
            "edit",
            &key,
            "--old",
            "**When:**",
            "--new",
            "**When (A):**",
            "--old",
            "**Holds:**",
            "--new",
            "**Holds (B):**",
        ],
    );
    let text = item_text(&fx, &key);
    assert!(text.contains("**When (A):** a"), "{text}");
    assert!(text.contains("**Holds (B):** b"), "{text}");
}

// One pair that cannot apply refuses the call and writes none of them.
// mutation: `box_edit_all` writes after each pair instead of once, after the last.
#[test]
fn edit_with_a_pair_that_cannot_apply_writes_no_pair() {
    let fx = typed_ledger(TYPED_BUGS);
    let key = file_item(
        &fx,
        "bug",
        "Two edits",
        "**When:** a\n\n**Holds:** b\n",
        &["--severity", "low"],
    );
    let said = refused_unchanged(
        &fx,
        &key,
        &[
            "edit",
            &key,
            "--old",
            "**When:**",
            "--new",
            "X",
            "--old",
            "absent",
            "--new",
            "Y",
        ],
    );
    assert!(said.contains("not found"), "{said}");
}

// `--old` and `--new` come in pairs: a call that gives them in different numbers cannot be read.
// mutation: `rewrite_flags` drops the count check of the pairs.
#[test]
fn edit_refuses_old_and_new_given_in_different_numbers() {
    let fx = typed_ledger(TYPED_BUGS);
    let key = file_item(
        &fx,
        "bug",
        "Two edits",
        "**When:** a\n\n**Holds:** b\n",
        &["--severity", "low"],
    );
    let said = refused_unchanged(
        &fx,
        &key,
        &[
            "edit",
            &key,
            "--old",
            "**When:**",
            "--old",
            "**Holds:**",
            "--new",
            "X",
        ],
    );
    assert!(said.contains("--old") && said.contains("--new"), "{said}");
}

// `add` takes `--title`, so an agent passes it to `edit` as well: it sets the title.
// mutation: `rewrite_flags` refuses `--title` as a flag of `edit`.
#[test]
fn edit_takes_title_as_a_flag_as_add_does() {
    let fx = typed_ledger(TYPED_BUGS);
    let key = file_item(&fx, "bug", "Old title", "body\n", &["--severity", "low"]);
    done(&fx, &["edit", &key, "--title", "A new title"]);
    let text = item_text(&fx, &key);
    assert!(text.contains("title: A new title"), "{text}");
    assert!(!text.contains("Old title"), "{text}");
}

// mutation: `moved` does not call `natural::apply`.
#[test]
fn fix_closes_a_bug_and_asks_nothing_close_does_not_ask() {
    let fx = typed_ledger(TYPED_BUGS);
    let recorded = file_item(
        &fx,
        "bug",
        "Recorded",
        "## Fix provenance\n\nNo commit holds it.\n",
        &[
            "--severity",
            "low",
            "--no_fix_commit",
            "nothing was committed",
        ],
    );
    done(&fx, &["fix", &recorded]);
    assert!(
        has_status(&fx, &recorded, "fixed"),
        "{}",
        item_text(&fx, &recorded)
    );

    // `close <entry> fixed` asks for no fix provenance, so `fix` asks for none.
    let bare = file_item(&fx, "bug", "Bare", "Broken.\n", &["--severity", "low"]);
    done(&fx, &["fix", &bare, "gone with the module"]);
    assert!(has_status(&fx, &bare, "fixed"), "{}", item_text(&fx, &bare));
    assert!(
        item_text(&fx, &bare).contains("gone with the module"),
        "the words after the entry are the reason: {}",
        item_text(&fx, &bare)
    );
}

#[test]
fn take_moves_a_bug_to_taken() {
    let fx = typed_ledger(TYPED_BUGS);
    let key = file_item(&fx, "bug", "Held", "Broken.\n", &["--severity", "low"]);
    done(&fx, &["take", &key]);
    assert!(has_status(&fx, &key, "taken"), "{}", item_text(&fx, &key));
}

#[test]
fn block_needs_the_revisit_date_and_takes_it_as_json() {
    let fx = typed_ledger(TYPED_TASKS);
    let key = file_item(&fx, "task", "Waits", "Later.\n", &[]);

    let stdout = refused_unchanged(&fx, &key, &["block", &key]);
    assert!(stdout.contains("revisit_by"), "{stdout}");

    done(
        &fx,
        &["block", &key, r#"{"fields":{"revisit_by":"2099-01-01"}}"#],
    );
    assert!(has_status(&fx, &key, "blocked"), "{}", item_text(&fx, &key));
    assert!(
        item_text(&fx, &key).contains("2099-01-01"),
        "{}",
        item_text(&fx, &key)
    );
}

const TYPED_LAWS: &str = "---\ntitle: Laws\nlifetime: ledger\ntype: law\n---\nBody.\n";

// mutation: `with_reading` adds nothing to a refused natural verb, so the first call of `block` and
// `enforce` shows no form for the date.
#[test]
fn a_natural_verb_refused_for_a_missing_date_shows_the_form_that_gives_it() {
    for (readme, kind, verb, status) in [
        (TYPED_TASKS, "task", "block", "blocked"),
        (TYPED_LAWS, "gotcha", "enforce", "in-force"),
    ] {
        let fx = typed_ledger(readme);
        let key = file_item(&fx, kind, "Waits", "Later.\n", &[]);
        let form = format!(
            "codescout box work/items {verb} <entry> '{{\"fields\":{{\"revisit_when\":\"<the event>\"}}}}' \
             or '{{\"fields\":{{\"revisit_by\":\"YYYY-MM-DD\"}}}}' (read as `edit <entry> --status {status}`)"
        );

        let stdout = refused_unchanged(&fx, &key, &[verb, &key]);
        assert!(stdout.contains("revisit_by"), "{verb}: {stdout}");
        assert!(
            stdout.contains(&format!("note: {form}\n")),
            "{verb}: {stdout}"
        );
        assert!(
            stdout.contains(&format!(
                "note: read `{verb}` as `edit {key} --status {status}`\n"
            )),
            "{verb}: {stdout}"
        );

        let out = boxed(&fx, &["work/items", verb, &key, "--json"]);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{verb}: {stdout}");
        let value: serde_json::Value = serde_json::from_str(&stdout)
            .unwrap_or_else(|e| panic!("one JSON object: {e}: {stdout}"));
        let notes = value["notes"].as_array().unwrap();
        assert!(notes.iter().any(|n| n == form.as_str()), "{verb}: {stdout}");
    }
}

// mutation: the usage note is added to every refused natural verb, not only one that lacks a date.
#[test]
fn a_natural_verb_refused_for_another_reason_adds_no_usage() {
    let fx = typed_ledger(BUGS_AND_TASKS);
    let bug = file_item(&fx, "bug", "A bug", "Broken.\n", &["--severity", "low"]);
    let stdout = refused_unchanged(&fx, &bug, &["block", &bug]);
    assert!(
        stdout.contains("is not a status of kind \"bug\""),
        "{stdout}"
    );
    assert!(!stdout.contains("YYYY-MM-DD"), "{stdout}");
}

// mutation: a refusal joins its remedy sentence a second time.
#[test]
fn a_refusal_of_an_entry_update_says_its_remedy_once() {
    let fx = typed_ledger(TYPED_TASKS);
    let key = file_item(&fx, "task", "Waits", "Later.\n", &[]);
    for args in [&["edit", &key, "--status", "blocked"][..], &["block", &key]] {
        let stdout = refused_unchanged(&fx, &key, args);
        assert_eq!(
            stdout.matches("fix each problem named").count(),
            1,
            "{args:?}: {stdout}"
        );
    }
}

#[test]
fn a_verb_of_another_type_writes_nothing() {
    let fx = typed_ledger(BUGS_AND_TASKS);
    let task = file_item(&fx, "task", "A task", "Do it.\n", &[]);
    let bug = file_item(&fx, "bug", "A bug", "Broken.\n", &["--severity", "low"]);

    // A terminal target (`close`) and one that is not (`edit`), on each side.
    for (key, verb, status, kind) in [
        (&task, "fix", "fixed", "task"),
        (&bug, "done", "done", "bug"),
        (&bug, "block", "blocked", "bug"),
    ] {
        let stdout = refused_unchanged(&fx, key, &[verb, key]);
        let want = format!("status \"{status}\" is not a status of kind \"{kind}\"");
        assert!(stdout.contains(&want), "{verb}: {stdout}");
    }
}

#[test]
fn close_and_edit_refuse_a_status_of_another_type_in_a_mixed_ledger() {
    let fx = typed_ledger(BUGS_AND_TASKS);
    let task = file_item(&fx, "task", "A task", "Do it.\n", &[]);

    for args in [
        &["close", &task, "fixed"][..],
        &["edit", &task, "--status", "zombie"],
    ] {
        let stdout = refused_unchanged(&fx, &task, args);
        assert!(
            stdout.contains("is not a status of kind \"task\""),
            "{args:?}: {stdout}"
        );
    }
}

#[test]
fn a_kind_alias_starts_at_the_initial_status_of_its_type_in_a_mixed_ledger() {
    let fx = typed_ledger(TASKS_AND_LAWS);
    // `task` is the first type, whose initial status is `open`; `gotcha` is a kind of `law`.
    let key = file_item(&fx, "gotcha", "A trap", "Watch out.\n", &[]);
    assert!(has_status(&fx, &key, "new"), "{}", item_text(&fx, &key));
}

// mutation: the pre-check hints of `close` and `edit --status` list the statuses of every type.
#[test]
fn the_hints_of_close_and_edit_list_the_statuses_of_the_entrys_kind() {
    let fx = typed_ledger(BUGS_AND_TASKS);
    let task = file_item(&fx, "task", "A task", "Do it.\n", &[]);

    for status in ["open", "bogus"] {
        let stdout = refused_unchanged(&fx, &task, &["close", &task, status]);
        assert!(
            stdout.contains("close with a terminal status: done, dropped, superseded\n"),
            "{status}: {stdout}"
        );
    }
    let stdout = refused_unchanged(&fx, &task, &["edit", &task, "--status", "bogus"]);
    assert!(
        stdout.contains("the statuses `edit` can set: blocked, open, taken\n"),
        "{stdout}"
    );
}

// mutation: `run` drops the note of a natural verb, or `with_notes` replaces the notes of the call.
#[test]
fn a_natural_verb_says_what_it_was_read_as() {
    let fx = typed_ledger(TYPED_BUGS);
    let first = file_item(&fx, "bug", "First", "Broken.\n", &["--severity", "low"]);
    let second = file_item(&fx, "bug", "Second", "Broken.\n", &["--severity", "low"]);

    let stdout = done(&fx, &["take", &first]);
    let note = format!("note: read `take` as `edit {first} --status taken`\n");
    assert!(stdout.contains(&note), "{stdout}");

    let stdout = done(&fx, &["fix", &second, "--json"]);
    let value: serde_json::Value =
        serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("one JSON object: {e}: {stdout}"));
    let notes = value["notes"].as_array().unwrap();
    let said = format!("read `fix` as `close {second} fixed`");
    assert!(notes.iter().any(|n| n == said.as_str()), "{stdout}");

    // The core verb says nothing about a reading.
    let stdout = done(&fx, &["close", &first, "fixed"]);
    assert!(!stdout.contains("read `"), "{stdout}");
}

// mutation: a natural verb that cannot be rewritten is answered as a verb the box does not have.
#[test]
fn a_natural_verb_without_its_entry_answers_with_its_usage() {
    let fx = typed_ledger(TYPED_TASKS);
    let key = file_item(&fx, "task", "A task", "Do it.\n", &[]);

    for args in [&["done"][..], &["take", "--tag", "x", &key]] {
        let stdout = refused_unchanged(&fx, &key, args);
        assert!(!stdout.contains("has no verb"), "{args:?}: {stdout}");
        let usage = format!("codescout box work/items {} <entry>", args[0]);
        assert!(stdout.contains(&usage), "{args:?}: {stdout}");
    }
    for args in [&["done", "--help"][..], &["help", "done"]] {
        let stdout = done(&fx, args);
        assert!(
            stdout.contains(
                "codescout box work/items done <entry> … (read as `close <entry> done`)\n"
            ),
            "{args:?}: {stdout}"
        );
        assert!(!stdout.contains("no verb"), "{args:?}: {stdout}");
    }
}

// mutation: a box of several collections says no collection has a verb that one's type has.
#[test]
fn a_box_of_several_collections_names_the_collection_whose_type_has_the_verb() {
    let fx = typed_ledger(TYPED_BUGS);
    collection_at(&fx, "work/todo", TYPED_TASKS);

    let out = boxed(&fx, &["work", "fix", "x"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    assert!(
        stdout.contains("name the collection: codescout box work/items fix"),
        "{stdout}"
    );
    assert!(!stdout.contains("work/todo"), "{stdout}");
}

// mutation: `find --meaning` on the key of a box of several collections is refused again, or
// searches one collection, or does not say which box it searched.
#[test]
fn find_meaning_on_a_box_of_several_collections_searches_all_of_them() {
    let fx = typed_ledger(TYPED_BUGS);
    collection_at(&fx, "work/todo", TYPED_TASKS);

    let out = boxed(&fx, &["work", "find", "--meaning", "broken thing"]);
    let stdout = text(&out.stdout);

    // No embedder here: the text of the collections is searched and a note says no index answered.
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert!(!stdout.contains("NOT DONE"), "{stdout}");
    assert!(stdout.contains("no semantic index answered"), "{stdout}");
    assert!(
        stdout.contains("2 collections of box work"),
        "both collections of the box are searched: {stdout}"
    );
}

// Pins the required-field refusal of a core type: it names the field and its values.
#[test]
fn add_without_the_severity_a_bug_requires_names_it_and_its_values() {
    let fx = typed_ledger(TYPED_BUGS);

    let body = body_file(&fx, "Broken.\n");
    let out = boxed(
        &fx,
        &[
            "work/items",
            "add",
            "--title",
            "No severity",
            "--text",
            "body",
            &body,
        ],
    );
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{stdout}");
    for word in ["severity", "high", "med", "low"] {
        assert!(stdout.contains(word), "{word}: {stdout}");
    }
}

// mutation: `box <box> <verb>` runs the box script when the call names no entry.
#[test]
fn a_box_script_named_like_a_verb_of_the_one_typed_collection_never_runs() {
    let fx = typed_ledger(TYPED_BUGS);
    let scripts = fx.root.join("docs/boxes/work/scripts");
    std::fs::create_dir_all(&scripts).unwrap();
    std::fs::write(scripts.join("fix.py"), "print('RAN box fix')\n").unwrap();
    let key = file_item(&fx, "bug", "Held", "Broken.\n", &["--severity", "low"]);
    let work = |args: &[&str]| {
        let out = boxed(&fx, &[&["work"], args].concat());
        (out.status.code(), text(&out.stdout))
    };

    let (code, stdout) = work(&["fix"]);
    assert_eq!(code, Some(2), "{stdout}");
    assert!(!stdout.contains("RAN box fix"), "{stdout}");
    assert!(
        stdout.contains("codescout box work/items fix <entry> … (read as `close <entry> fixed`)"),
        "{stdout}"
    );
    let (code, stdout) = work(&["fix", "--help"]);
    assert_eq!(code, Some(0), "{stdout}");
    assert!(stdout.contains("fix <entry>"), "{stdout}");

    let (_, card) = work(&[]);
    assert!(
        card.contains("shadowed box scripts, never run: docs/boxes/work/scripts/fix.py\n"),
        "{card}"
    );
    assert!(!card.contains("box verbs:"), "{card}");
    let (code, report) = work(&["check"]);
    assert_eq!(code, Some(1), "{report}");
    assert!(
        report.contains(
            "docs/boxes/work/scripts/fix.py: a box script with the name of a verb of the box's \
             type is never run; give it another name\n"
        ),
        "{report}"
    );

    let (code, stdout) = work(&["fix", &key]);
    assert_eq!(code, Some(0), "{stdout}");
    assert!(!stdout.contains("RAN box fix"), "{stdout}");
    assert!(has_status(&fx, &key, "fixed"), "{}", item_text(&fx, &key));

    // A box of several collections takes no natural verb at its key, so its script runs.
    collection_at(&fx, "work/todo", TYPED_TASKS);
    let (code, stdout) = work(&["fix"]);
    assert_eq!(code, Some(0), "{stdout}");
    assert!(stdout.contains("RAN box fix"), "{stdout}");
}

// ---- a citation of another repository ------------------------------------------------------------

/// Every entry of `dir` with its size and modification time, sorted by name, and the folder's own
/// modification time.
fn listing(
    dir: &std::path::Path,
) -> (
    Vec<(String, u64, std::time::SystemTime)>,
    std::time::SystemTime,
) {
    let mut rows: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            let meta = e.metadata().unwrap();
            (
                e.file_name().to_string_lossy().into_owned(),
                meta.len(),
                meta.modified().unwrap(),
            )
        })
        .collect();
    rows.sort();
    (rows, std::fs::metadata(dir).unwrap().modified().unwrap())
}

// mutation: open the other repository's index `mode=ro` instead of `immutable=1` (it writes a
// `-shm` file, so the listing changes); cite the missing key no more (the exit code becomes 0);
// empty the `members` of the umbrella (`target` is then in no scan folder: the finding becomes
// "reads as repository target, key kept: no umbrella member or checkout near the scan folders ...").
#[test]
fn a_citation_of_another_repository_is_checked_through_the_binary() {
    let fx = fixture();
    // The checked repository `citer`: a box `l/l` with one live entry that cites a key `kept` that
    // the target holds and a key `zzz` that it does not.
    opt_in(&fx);
    put(&fx, ".codescout/repo.toml", "name = \"citer\"\n");
    put(&fx, "docs/boxes/l/l/readme.md", LEDGER);
    put(
        &fx,
        "docs/boxes/l/l/note.md",
        "---\nentry_kind: f\ntitle: Cites\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-11-10\nlog:\n- 2026-11-10 open created codescout:a\n---\nThe first is [[target/kept]].\nThe second is [[target/zzz]].\n",
    );
    commit_all(&fx);

    // The other repository `target`: opted in, with a document `kept`.
    // It lives in a temp folder of its own, not beside `citer`, so the scan folders around `citer`
    // do not reach it: only the umbrella of the workspace file names it.
    let elsewhere = tempfile::tempdir().unwrap();
    let target = elsewhere.path().join("target");
    std::fs::create_dir_all(target.join(".codescout")).unwrap();
    git(&target, &["init", "-q"]);
    std::fs::write(target.join(".codescout/repo.toml"), "name = \"target\"\n").unwrap();
    std::fs::write(target.join(".gitignore"), "/.codescout/derived.db*\n").unwrap();
    std::fs::create_dir_all(target.join("docs")).unwrap();
    std::fs::write(target.join("docs/kept.md"), "# Kept\n").unwrap();
    git(&target, &["add", "-A"]);
    git(&target, &["commit", "-q", "-m", "target"]);
    // A read of the target builds its derived index.
    let built = door_in(
        &fx,
        &target,
        &serde_json::json!({"action": "get", "id": "kept"}),
    );
    let said = format!("{}{}", text(&built.stdout), text(&built.stderr));
    assert!(
        said.contains("\"key\":\"kept\""),
        "the target is served: {said}"
    );
    assert!(target.join(".codescout/derived.db").is_file());

    // One umbrella holds both; the file reaches the child process only.
    let workspace = fx.state.path().join("umbrella.toml");
    std::fs::write(
        &workspace,
        format!(
            "[[umbrella]]\nname = \"both\"\nmembers = [{:?}, {:?}]\n",
            fx.root.display().to_string(),
            target.display().to_string()
        ),
    )
    .unwrap();
    let check = || {
        boxed_at_with(
            &fx,
            &fx.root,
            None,
            &["l/l", "check"],
            &[("LIBRARIAN_WORKSPACE", workspace.as_path())],
        )
    };

    let before = listing(&target.join(".codescout"));
    let out = check();
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}{}", text(&out.stderr));
    assert_eq!(stdout.matches("zzz").count(), 2, "{stdout}");
    assert!(
        stdout.contains("note.md:11: [[target/zzz]] names no document zzz of target (at "),
        "{stdout}"
    );
    assert!(!stdout.contains("kept"), "{stdout}");
    assert_eq!(
        listing(&target.join(".codescout")),
        before,
        "the check wrote nothing in the other repository"
    );

    // No derived index: the citations are not checked, which is a note and no finding.
    for file in std::fs::read_dir(target.join(".codescout")).unwrap() {
        let path = file.unwrap().path();
        if path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("derived.db"))
        {
            std::fs::remove_file(path).unwrap();
        }
    }
    let out = check();
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    assert!(
        stdout.contains("2 citations of target not checked: no derived index"),
        "{stdout}"
    );
    assert!(!stdout.contains("names no document"), "{stdout}");
    assert!(
        !target.join(".codescout/derived.db").exists(),
        "the check built no index in the other repository"
    );
}

/// A box entry with the frontmatter lines `keys` and the text `notes` after its first paragraph.
fn lamp_entry(keys: &str, notes: &str) -> String {
    format!("---\nkind: entry\n{keys}---\n\nThe lamp flickers.\n{notes}")
}

/// A repository whose box entries are merged by `driver`, on the branch `target`.
struct MergeRepo {
    fx: Fixture,
    dir: std::path::PathBuf,
    driver: String,
}

impl MergeRepo {
    const FILE: &'static str = "docs/boxes/l/l/a lamp.md";

    /// `words` are what git puts after `codescout box merge-entry`.
    fn new(words: &str) -> MergeRepo {
        let fx = fixture();
        let dir = fx.state.path().join("repo");
        std::fs::create_dir_all(dir.join("docs/boxes/l/l")).unwrap();
        let driver = format!(
            "merge.box-entry.driver='{}' box merge-entry {words}",
            env!("CARGO_BIN_EXE_codescout")
        );
        let repo = MergeRepo { fx, dir, driver };
        repo.ok(&["init", "-q", "-b", "target"]);
        std::fs::write(
            repo.dir.join(".gitattributes"),
            "docs/boxes/**/*.md merge=box-entry\n",
        )
        .unwrap();
        repo
    }

    fn git(&self, args: &[&str]) -> Output {
        let mut cmd = Command::new("git");
        cmd.args(["-c", &self.driver, "-c", "commit.gpgsign=false"])
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(&self.dir)
            .env("HOME", self.fx.state.path())
            .env("XDG_STATE_HOME", self.fx.state.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1");
        for var in [
            "GIT_DIR",
            "GIT_INDEX_FILE",
            "GIT_WORK_TREE",
            "GIT_PREFIX",
            "GIT_COMMON_DIR",
            "GIT_OBJECT_DIRECTORY",
        ] {
            cmd.env_remove(var);
        }
        cmd.output().unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.git(args);
        assert!(out.status.success(), "{args:?}: {}", text(&out.stderr));
        text(&out.stdout).trim().to_string()
    }

    fn commit(&self, content: &str) {
        std::fs::write(self.dir.join(Self::FILE), content).unwrap();
        self.ok(&["add", "-A"]);
        self.ok(&["commit", "-q", "-m", "c"]);
    }
}

// mutation: git does not reach the driver, the driver writes to stdout (the tree id of
// `git merge-tree` is the first line there) or to another file, or a conflict exits 0.
#[test]
fn git_merge_tree_runs_the_driver() {
    let r = MergeRepo::new("%O %A %B %P");
    r.commit(&lamp_entry("status: open\n", ""));
    r.ok(&["checkout", "-q", "-b", "work"]);
    r.commit(&lamp_entry("status: open\n", "\nTheirs.\n"));
    r.ok(&["checkout", "-q", "-b", "other", "target"]);
    r.commit(&lamp_entry("status: open\narea: attic\n", "\nOther.\n"));
    r.ok(&["checkout", "-q", "target"]);
    r.commit(&lamp_entry("status: open\narea: hall\n", "\nOurs.\n"));

    let out = r.git(&["merge-tree", "--write-tree", "target", "work"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", text(&out.stderr));
    let tree = stdout.lines().next().unwrap();
    let merged = r.ok(&["show", &format!("{tree}:{}", MergeRepo::FILE)]);
    let want = lamp_entry("status: open\narea: hall\n", "\nOurs.\n\nTheirs.\n");
    assert_eq!(merged, want.trim_end());
    assert_eq!(r.ok(&["status", "--porcelain"]), "", "no file is left");

    let out = r.git(&["merge-tree", "--write-tree", "target", "other"]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}{}", text(&out.stderr));
    assert!(stdout.contains("CONFLICT (content)"), "{stdout}");
    let tree = stdout.lines().next().unwrap();
    let merged = r.ok(&["show", &format!("{tree}:{}", MergeRepo::FILE)]);
    assert!(
        merged.contains("<<<<<<< ours\narea: hall\n=======\narea: attic\n>>>>>>> theirs\n"),
        "{merged}"
    );
}

// mutation: a failure exits 128 or less, which git reads as a conflict: the file then has no
// markers, and `git commit -a` drops the side that was not merged.
#[test]
fn git_merge_stops_when_the_driver_fails() {
    // The third file does not exist.
    let r = MergeRepo::new("%O %A %B.gone %P");
    r.commit(&lamp_entry("status: open\n", ""));
    r.ok(&["checkout", "-q", "-b", "work"]);
    r.commit(&lamp_entry("status: open\n", "\nTheirs.\n"));
    r.ok(&["checkout", "-q", "target"]);
    r.commit(&lamp_entry("status: open\n", "\nOurs.\n"));
    let head = r.ok(&["rev-parse", "HEAD"]);

    let out = r.git(&["merge", "--no-edit", "work"]);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(
        stderr.contains("NOT DONE — cannot read the theirs version of docs/boxes/l/l/a lamp.md"),
        "{stderr}"
    );
    assert_eq!(r.ok(&["status", "--porcelain"]), "", "{stderr}");
    assert!(!r.dir.join(".git/MERGE_HEAD").exists(), "{stderr}");
    assert_eq!(r.ok(&["rev-parse", "HEAD"]), head);
}

// mutation: a failure or a usage error exits with the 2 of a box verb or of the argument parser, a
// binary file stops the merge, or the help does not exit 0. (The exit of a panic is tested in
// `merge_entry.rs`: no input of this binary is known to make one.)
#[test]
fn merge_entry_exits_0_1_or_129() {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;

    let fx = fixture();
    let temp = |name: &str, bytes: &[u8]| std::fs::write(fx.root.join(name), bytes).unwrap();
    let at = |name: &str| std::fs::read(fx.root.join(name)).unwrap();
    let low = lamp_entry("status: open\n", "");
    let high = lamp_entry("status: open\narea: hall\n", "");
    temp("b", low.as_bytes());
    temp("t", high.as_bytes());
    let reset = || temp("o", low.as_bytes());
    let check = |args: &[&str], want: i32| -> Output {
        let out = boxed(&fx, args);
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(want), "{args:?}: {stderr}");
        if want != 0 {
            assert_eq!(text(&out.stdout), "", "{args:?}");
            assert!(stderr.contains("NOT DONE — "), "{args:?}: {stderr}");
        }
        out
    };

    reset();
    check(&["merge-entry", "b", "o", "t", "a.md"], 0);
    assert_eq!(at("o"), high.as_bytes());

    reset();
    for args in [
        // A file that is not there.
        &["merge-entry", "b", "o", "gone", "a.md"][..],
        &["merge-entry", "b", "gone", "t"],
        // Wrong arguments, the ones the argument parser would refuse included.
        &["merge-entry"],
        &["merge-entry", "b", "o"],
        &["merge-entry", "b", "o", "t", "a.md", "more"],
        &["merge-entry", "--bogus", "o", "t"],
        &["merge-entry", "b", "o", "t", "a.md", "--project"],
        &["merge-entry", "--project"],
        &["--bogus", "merge-entry", "b", "o", "t"],
        &["--json", "merge-entry", "b", "o", "t"],
        &["--project", ".", "merge-entry", "b", "o", "t"],
    ] {
        check(args, 129);
        assert_eq!(at("o"), low.as_bytes(), "{args:?}");
    }

    // A folder that takes no new file: the result cannot be written.
    let locked = fx.root.join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::write(locked.join("o"), &low).unwrap();
    let mode = |m: u32| std::fs::set_permissions(&locked, PermissionsExt::from_mode(m)).unwrap();
    mode(0o555);
    let is_locked = std::fs::write(locked.join("probe"), "").is_err(); // root writes anyway
    if is_locked {
        check(&["merge-entry", "b", "locked/o", "t"], 129);
    }
    mode(0o755);
    if is_locked {
        assert_eq!(at("locked/o"), low.as_bytes());
    }

    // A binary file that is no entry.
    for (name, bytes) in [("bb", b"a\0"), ("bo", b"b\0"), ("bt", b"c\0")] {
        temp(name, bytes);
    }
    let out = check(&["merge-entry", "bb", "bo", "bt", "a.png"], 1);
    let stderr = text(&out.stderr);
    assert!(stderr.contains("a.png is a binary file"), "{stderr}");
    assert_eq!(at("bo"), b"b\0");

    for args in [
        &["merge-entry", "--help"][..],
        &["merge-entry", "-h"],
        &["merge-entry", "b", "o", "--help", "--project"],
        &["--help", "merge-entry"],
        &["help", "merge-entry"],
    ] {
        let stdout = text(&check(args, 0).stdout);
        assert!(
            stdout.contains("codescout box merge-entry <base>"),
            "{stdout}"
        );
    }

    // A path that is not UTF-8.
    reset();
    let mut cmd = box_command(&fx, &fx.root, None, &["merge-entry", "b", "o", "t"]);
    cmd.arg(std::ffi::OsStr::from_bytes(b"docs/\xff.md"));
    assert_eq!(cmd.output().unwrap().status.code(), Some(0));
    assert_eq!(at("o"), high.as_bytes());
}

// mutation: a merge that cannot write the scratch files of `git merge-file` exits 1 as a conflict,
// with the whole body between markers and no reason, or writes `<ours>`, or says nothing on stderr.
#[test]
fn merge_entry_that_cannot_write_its_scratch_files_exits_129() {
    let fx = fixture();
    // An edit inside the body: no rule of appended texts can stand in for git merge-file.
    let low = lamp_entry("status: open\n", "");
    let high =
        lamp_entry("status: open\narea: hall\n", "").replace("flickers.", "flickers at dusk.");
    for (name, text) in [("b", &low), ("o", &low), ("t", &high)] {
        std::fs::write(fx.root.join(name), text).unwrap();
    }
    // The scratch files go to the folder TMPDIR names, which is not there.
    let missing = fx.state.path().join("no-such-folder");
    let words = ["merge-entry", "b", "o", "t", "a.md"];
    let out = box_command_with(&fx, &fx.root, None, &words, &[("TMPDIR", &missing)])
        .output()
        .unwrap();
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(129), "{stderr}");
    assert_eq!(text(&out.stdout), "");
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(stderr.starts_with("NOT DONE — "), "{stderr}");
    assert!(stderr.contains("scratch"), "{stderr}");
    assert!(stderr.contains("a.md is unchanged"), "{stderr}");
    assert_eq!(std::fs::read_to_string(fx.root.join("o")).unwrap(), low);
}

// mutation: the merge goes through the steps of a box call (the skeleton, the sweep, the usage
// row), so it writes in the repository; a refusal goes to stdout or exits 0.
#[test]
fn merge_entry_writes_its_result_and_nothing_else() {
    let fx = fixture();
    let temp = |name: &str, content: &str| {
        std::fs::write(fx.root.join(name), content).unwrap();
    };
    let closed = |status: &str| {
        let keys = format!("status: {status}\nclosed: 2026-12-17\nlog:\n- '2026-12-17 open -> {status} codescout:a'\n");
        lamp_entry(&keys, "")
    };
    temp("b", &lamp_entry("status: open\n", ""));
    temp("o", &closed("done"));
    temp("t", &closed("superseded"));
    let names = || {
        let mut names = Vec::new();
        for dir in [&fx.root, &fx.root.join(".codescout"), &fx.root.join(".git")] {
            for file in std::fs::read_dir(dir).unwrap() {
                names.push(file.unwrap().path());
            }
        }
        names.sort();
        names
    };
    let before = names();
    let run = |theirs: &str| {
        boxed_in(
            &fx,
            Some("s1"),
            &["merge-entry", "b", "o", theirs, "docs/boxes/l/l/a.md"],
        )
    };
    let out = run("missing");
    assert_eq!(out.status.code(), Some(129));
    assert_eq!(text(&out.stdout), "");
    let stderr = text(&out.stderr);
    assert!(stderr.contains("NOT DONE — cannot read "), "{stderr}");
    assert!(
        stderr.contains("; docs/boxes/l/l/a.md is unchanged"),
        "{stderr}"
    );
    assert_eq!(
        std::fs::read_to_string(fx.root.join("o")).unwrap(),
        closed("done")
    );

    let out = run("t");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "");
    let merged = std::fs::read_to_string(fx.root.join("o")).unwrap();
    assert!(
        merged
            .contains("<<<<<<< ours\nstatus: done\n=======\nstatus: superseded\n>>>>>>> theirs\n"),
        "{merged}"
    );
    assert_eq!(names(), before);
}

// ---- the remedy of a write on a spent branch ---------------------------------------------------

/// A repository whose target is `dev` and whose branch `work` is checked out at `here`: the main
/// checkout, where no checkout is on `dev`, or a linked worktree beside the main checkout, which is
/// on `dev` then.
struct OnWork {
    fx: Fixture,
    here: std::path::PathBuf,
}

const RETRIES: &str = "docs/boxes/l/l/2026-11-05-retries.md";

/// [`OnWork`] with the collections `l/l` (`commit` is its `commit:` line), `m/m` and the stream
/// `s/s`, and one code commit on `work`. `dev` does not hold that commit yet ([`land`]).
fn on_work(commit: &str, linked: bool) -> OnWork {
    let fx = repo_fixture();
    for (k, v) in [
        ("user.name", "t"),
        ("user.email", "t@example.com"),
        ("commit.gpgsign", "false"),
    ] {
        git(&fx.root, &["config", k, v]);
    }
    let statuses = "statuses: {open: open, done: terminal, promoted: terminal, superseded: terminal, dropped: terminal}\ninitial_status: open\n";
    put(&fx, ".gitignore", "/.codescout/derived.db*\n.codescout/\n");
    put(&fx, "src/lib.rs", LIB_RS);
    put(&fx, "code.txt", "one\ntwo\nthree\n");
    collection_at(
        &fx,
        "l/l",
        &format!("---\ntitle: L\nlifetime: ledger\nentry_kinds: [note, decision]\n{statuses}{commit}---\nBody.\n"),
    );
    collection_at(
        &fx,
        "m/m",
        &format!("---\ntitle: M\nlifetime: ledger\nentry_kinds: [note]\n{statuses}---\nBody.\n"),
    );
    collection_at(
        &fx,
        "s/s",
        &format!("---\ntitle: S\nlifetime: stream\nentry_kinds: [note]\nexit_when: it ships\n{statuses}---\nBody.\n"),
    );
    put(
        &fx,
        RETRIES,
        "---\nentry_kind: note\ntitle: Retries end late\nstatus: open\nstatus_since: 2026-11-05\ncreated: 2026-11-05\n---\nThe retry budget runs out.\n",
    );
    put(
        &fx,
        "docs/boxes/l/l/2026-11-05-old-rule.md",
        &decision_file(
            "Old rule",
            "open",
            "2026-11-05",
            &anchors_of(LIB_RS, "src/lib.rs#alpha"),
            "",
        ),
    );
    commit_all(&fx);
    git(&fx.root, &["branch", "-M", "dev"]);
    git(
        &fx.root,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/dev",
        ],
    );
    git(&fx.root, &["checkout", "-q", "-b", "work"]);
    put(&fx, "code.txt", "one\nfix\nthree\n");
    commit_all(&fx);
    let mut here = fx.root.clone();
    if linked {
        git(&fx.root, &["checkout", "-q", "dev"]);
        here = fx.state.path().join("wt");
        git(
            &fx.root,
            &["worktree", "add", "-q", here.to_str().unwrap(), "work"],
        );
    }
    OnWork { fx, here }
}

impl OnWork {
    /// Commit on `dev` what `change` does to a checkout of it.
    fn on_dev(&self, change: impl Fn(&std::path::Path)) {
        let linked = self.here != self.fx.root;
        let side = self.fx.state.path().join("side");
        let at = if linked { &self.fx.root } else { &side };
        if !linked {
            git(
                &self.fx.root,
                &["worktree", "add", "-q", side.to_str().unwrap(), "dev"],
            );
        }
        change(at);
        git(at, &["add", "-A"]);
        git(at, &["commit", "-q", "-m", "on dev"]);
        if !linked {
            git(
                &self.fx.root,
                &["worktree", "remove", "--force", side.to_str().unwrap()],
            );
        }
    }

    /// Land the code commit of `work` on `dev`, and change the entry [`RETRIES`] there.
    fn land(&self) {
        self.on_dev(|at| {
            std::fs::write(at.join("code.txt"), "one\nfix\nthree\n").unwrap();
        });
        self.on_dev(|at| {
            let path = at.join(RETRIES);
            let text = std::fs::read_to_string(&path).unwrap();
            std::fs::write(&path, format!("{text}Only on dev.\n")).unwrap();
        });
    }

    /// `codescout box <args>` at `here` with `input` on stdin, in the session `s1`; its exit code
    /// and what it said, stdout first.
    fn run(&self, args: &[&str], input: &str) -> (i32, String) {
        self.run_at(&self.here, args, input)
    }

    fn run_at(&self, dir: &std::path::Path, args: &[&str], input: &str) -> (i32, String) {
        let given = self.fx.state.path().join("input");
        std::fs::write(&given, input).unwrap();
        let out = box_command(&self.fx, dir, Some("s1"), args)
            .stdin(std::fs::File::open(&given).unwrap())
            .output()
            .unwrap();
        (
            out.status.code().unwrap(),
            format!("{}{}", text(&out.stdout), text(&out.stderr)),
        )
    }

    /// Run the printed remedy as a shell script at `here`, `codescout` being the binary of this
    /// test; each command must succeed.
    fn follow(&self, remedy: &str) -> String {
        let (ok, said) = self.try_follow(remedy);
        assert!(ok, "{remedy}\n{said}");
        said
    }

    /// [`OnWork::follow`] that may fail: whether `sh -e` ran to the end, and what it said.
    fn try_follow(&self, remedy: &str) -> (bool, String) {
        let bin = self.fx.state.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join("codescout");
        if !exe.exists() {
            std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_codescout"), &exe).unwrap();
        }
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        let like = box_command(&self.fx, &self.here, Some("s1"), &[]);
        let mut sh = Command::new("sh");
        sh.args(["-e", "-c", remedy]).current_dir(&self.here);
        for (name, value) in like.get_envs() {
            match value {
                Some(value) => sh.env(name, value),
                None => sh.env_remove(name),
            };
        }
        let out = sh.env("PATH", path).output().unwrap();
        let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
        (out.status.success(), said)
    }

    /// A checkout on `dev` once the remedy ran: the one git lists on it, else a new linked worktree
    /// on it, because a remedy with no checkout on `dev` commits through a worktree it removes again.
    fn dev(&self) -> std::path::PathBuf {
        let listed = git(&self.fx.root, &["worktree", "list", "--porcelain"]);
        let mut dir = None;
        for line in listed.lines() {
            if let Some(d) = line.strip_prefix("worktree ") {
                dir = Some(std::path::PathBuf::from(d));
            }
            if line == "branch refs/heads/dev" {
                return dir.unwrap();
            }
        }
        let view = self.fx.state.path().join("dev-view");
        git(
            &self.fx.root,
            &["worktree", "add", "-q", view.to_str().unwrap(), "dev"],
        );
        view
    }

    /// Remove the worktree [`OnWork::dev`] added, so the next remedy finds no checkout on `dev`.
    fn drop_view(&self) {
        let view = self.fx.state.path().join("dev-view");
        if view.exists() {
            git(
                &self.fx.root,
                &["worktree", "remove", "--force", view.to_str().unwrap()],
            );
        }
    }

    /// The entry files on `dev` below `docs/boxes/<address>` whose text holds `words`, committed or not.
    fn holding(&self, address: &str, words: &str) -> Vec<String> {
        let dir = self.dev().join("docs/boxes").join(address);
        entries_under(&dir)
            .into_iter()
            .filter(|p| p.is_file() && std::fs::read_to_string(p).is_ok_and(|t| t.contains(words)))
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    /// Nothing is left of the write on `work`: the linked worktree goes without `--force`.
    fn nothing_left(&self) {
        assert_eq!(git(&self.here, &["status", "--porcelain"]), "", "left here");
        if self.here != self.fx.root {
            git(
                &self.fx.root,
                &["worktree", "remove", self.here.to_str().unwrap()],
            );
        }
    }
}

/// The commands a refusal of the drift guard printed: the lines under its reason.
fn remedy_of(said: &str) -> String {
    let start = said
        .split_once(" is spent: ")
        .unwrap_or_else(|| panic!("no refusal: {said}"))
        .1;
    start
        .lines()
        .skip(1)
        .take_while(|l| {
            ["git ", "mv ", "mkdir ", "cd ", "codescout ", "# "]
                .iter()
                .any(|w| l.starts_with(w))
        })
        .map(|l| format!("{l}\n"))
        .collect()
}

// mutation: the remedy of a new entry leaves the file behind, commits it on the spent branch, or
// names a path that is not there.
#[test]
fn a_new_entry_refused_on_a_spent_branch_lands_by_the_printed_commands() {
    for linked in [false, true] {
        let w = on_work("commit: new-entries\n", linked);
        w.land();
        let work = git(&w.fx.root, &["rev-parse", "work"]);
        let add = [
            "l",
            "add",
            "--kind",
            "note",
            "--title",
            "Queue depth",
            "--text",
            "body",
            "-",
        ];
        let (code, said) = w.run(&add, "The queue grows.\n");
        assert_eq!(code, 1, "{said}");
        assert_eq!(said.matches(" is spent: ").count(), 1, "{said}");
        w.follow(&remedy_of(&said));
        let files = w.holding("l/l", "The queue grows.");
        assert_eq!(files.len(), 1, "linked={linked}: {files:?}");
        let rel = format!("docs/boxes/l/l/{}", files[0]);
        assert_eq!(
            git(&w.dev(), &["log", "--format=%s", "--", &rel]),
            format!(
                "docs(trackers): l/l: add {}",
                files[0].strip_suffix(".md").unwrap()
            )
        );
        assert_eq!(git(&w.dev(), &["rev-parse", "work"]), work);
        assert_eq!(git(&w.dev(), &["status", "--porcelain"]), "");
        let (code, said) = w.run_at(&w.dev(), &["l", "check"], "");
        assert_eq!(code, 0, "{said}");
        w.nothing_left();
    }
}

// mutation: the edited file is carried over the target's version of the entry; or the edit is made
// on the spent branch again.
#[test]
fn an_edit_refused_on_a_spent_branch_is_made_again_on_the_targets_version() {
    for linked in [false, true] {
        for commit in ["", "commit: batched\n"] {
            let w = on_work(commit, linked);
            w.land();
            let (code, said) = w.run(&["l", "now", "retries", r#"{"text": "It's next."}"#], "");
            assert_eq!(code, 0, "{said}");
            assert_eq!(said.matches(" is spent: ").count(), 1, "{said}");
            assert!(said.contains(RETRIES), "{said}");
            w.follow(&remedy_of(&said));
            let now = std::fs::read_to_string(w.dev().join(RETRIES)).unwrap();
            assert_eq!(now.matches("Only on dev.").count(), 1, "{now}");
            assert_eq!(now.matches("It's next.").count(), 1, "{now}");
            if linked {
                w.nothing_left();
            }
        }
    }
}

// mutation: the remedy restores a file that held earlier uncommitted text, which is then lost.
#[test]
fn a_file_with_earlier_changes_is_never_restored() {
    for linked in [false, true] {
        let w = on_work("", linked);
        w.land();
        w.run(&["l", "now", "retries", r#"{"text": "First step."}"#], "");
        let edit = r#"{"old": "First step.", "new": "First step. Second step."}"#;
        let (code, said) = w.run(&["l", "edit", "retries", edit], "");
        assert_eq!(code, 0, "{said}");
        assert!(!said.contains("git restore"), "{said}");
        assert!(
            said.contains(&format!(
                "{RETRIES} held uncommitted changes before this write"
            )),
            "{said}"
        );
        w.follow(&remedy_of(&said));
        let here = std::fs::read_to_string(w.here.join(RETRIES)).unwrap();
        assert!(here.contains("First step. Second step."), "{here}");
    }
}

// mutation: the printed line drops the text that came on stdin or from a file, so it runs with an
// empty one.
#[test]
fn a_text_from_stdin_or_a_file_is_not_put_on_the_printed_line() {
    for source in ["-", "given.txt"] {
        for linked in [false, true] {
            let w = on_work("", linked);
            w.land();
            let file = w.fx.state.path().join("given.txt");
            std::fs::write(&file, "From a file.\n").unwrap();
            let source = match source {
                "-" => "-",
                _ => file.to_str().unwrap(),
            };
            let (code, said) = w.run(
                &["l", "now", "retries", "--text", "body", source],
                "Typed.\n",
            );
            assert_eq!(code, 0, "{said}");
            let remedy = remedy_of(&said);
            assert!(remedy.contains("with the same text"), "{said}");
            assert!(!remedy.contains("--text"), "{said}");
            w.follow(&remedy);
            let now = std::fs::read_to_string(w.dev().join(RETRIES)).unwrap();
            assert!(now.ends_with("Only on dev.\n"), "{now}");
        }
    }
}

/// On `dev`, move the collection `l/l` to `q/l` and write the move into the map when `mapped`.
fn move_the_box_on_dev(w: &OnWork, mapped: bool) {
    w.on_dev(|at| {
        let boxes = at.join("docs/boxes");
        std::fs::create_dir_all(boxes.join("q")).unwrap();
        std::fs::write(boxes.join("q/readme.md"), "---\nkind: box\ntitle: q\n---\n").unwrap();
        std::fs::rename(boxes.join("l/l"), boxes.join("q/l")).unwrap();
        std::fs::remove_dir_all(boxes.join("l")).unwrap();
        if mapped {
            std::fs::write(
                boxes.join("moves.toml"),
                "[[move]]\nid = \"a\"\nfrom = \"l/l\"\nto = \"q/l\"\ndate = \"2026-12-18\"\n",
            )
            .unwrap();
        }
    });
}

// mutation: the remedy names the place the box had when the branch was cut, so the entry is filed in
// a folder the target does not have, and the edit finds no box.
#[test]
fn a_box_that_moved_on_the_target_takes_the_write_at_its_new_place() {
    for linked in [false, true] {
        let w = on_work("commit: new-entries\n", linked);
        w.land();
        move_the_box_on_dev(&w, true);
        let (_, said) = w.run(&["l", "now", "retries", r#"{"text": "Next."}"#], "");
        let edit = remedy_of(&said);
        w.follow(&edit);
        assert_eq!(
            w.holding("q/l", "Next."),
            ["2026-11-05-retries.md"],
            "{edit}"
        );
        git(&w.dev(), &["checkout", "-q", "--", "."]);
        w.drop_view();
        let add = [
            "l",
            "add",
            "--kind",
            "note",
            "--title",
            "Queue depth",
            "--text",
            "body",
            "-",
        ];
        let (_, said) = w.run(&add, "The queue grows.\n");
        let remedy = remedy_of(&said);
        w.follow(&remedy);
        assert_eq!(w.holding("q/l", "The queue grows.").len(), 1, "{remedy}");
        assert_eq!(git(&w.dev(), &["status", "--porcelain"]), "", "{remedy}");
        assert!(!w.dev().join("docs/boxes/l").exists(), "{remedy}");
    }
}

// mutation: the remedy says to run the verb again at a path the target does not have, and does not
// say how to find the entry.
#[test]
fn an_entry_that_is_not_on_the_target_is_named_by_its_key() {
    let w = on_work("", false);
    w.land();
    move_the_box_on_dev(&w, false);
    let (_, said) = w.run(&["l", "now", "retries", r#"{"text": "Next."}"#], "");
    let remedy = remedy_of(&said);
    assert!(
        remedy.contains("codescout box find 2026-11-05-retries"),
        "{said}"
    );
    assert!(
        !remedy.lines().any(|l| l.starts_with("codescout")),
        "no line that names the old box: {said}"
    );
}

// mutation: a verb that files one entry and changes another is run again whole, so the new entry is
// there twice; or the change of the other entry is left out; or the promoted entry is built from the
// spent branch's copy of the source, without the target's text.
#[test]
fn a_write_of_both_kinds_lands_each_once() {
    for linked in [false, true] {
        let w = on_work("", linked);
        w.land();
        let args = [
            "l",
            "supersede",
            "2026-11-05-old-rule",
            "--title",
            "New rule",
            "--text",
            "body",
            "-",
        ];
        let (code, said) = w.run(&args, "The new text.\n");
        assert_eq!(code, 0, "{said}");
        assert_eq!(said.matches(" is spent: ").count(), 1, "{said}");
        w.follow(&remedy_of(&said));
        assert_eq!(w.holding("l/l", "The new text.").len(), 1, "{said}");
        let old = w.dev().join("docs/boxes/l/l/2026-11-05-old-rule.md");
        let old = std::fs::read_to_string(old).unwrap();
        assert!(old.contains("status: superseded\n"), "{old}");
        assert!(old.contains("**Superseded by:** [["), "{old}");

        let w = on_work("", linked);
        w.land();
        let (code, said) = w.run(&["l", "promote", "retries", "--to", "m"], "");
        assert_eq!(code, 0, "{said}");
        assert_eq!(said.matches(" is spent: ").count(), 1, "{said}");
        w.follow(&remedy_of(&said));
        assert_eq!(w.holding("m/m", "The retry budget").len(), 1, "{said}");
        assert_eq!(w.holding("m/m", "Only on dev.").len(), 1, "{said}");
        let source = std::fs::read_to_string(w.dev().join(RETRIES)).unwrap();
        assert!(source.contains("status: promoted\n"), "{source}");
        assert!(source.contains("Only on dev."), "{source}");
        if linked {
            w.nothing_left();
        }
    }
}

// mutation: the files that came with the entry, or the line its `.hidden/` folder needs in
// `.gitignore`, stay behind.
#[test]
fn the_files_of_a_new_entry_go_with_it() {
    // `--hidden` in a linked worktree is a refusal of its own.
    for (hidden, linkeds) in [(false, &[false, true][..]), (true, &[false][..])] {
        for &linked in linkeds {
            let w = on_work("commit: new-entries\n", linked);
            w.land();
            let file = w.fx.state.path().join("trace.log");
            std::fs::write(&file, "a trace\n").unwrap();
            let file = file.to_str().unwrap();
            let mut add = vec![
                "l",
                "add",
                "--kind",
                "note",
                "--title",
                "Queue depth",
                "--text",
                "body",
                "-",
            ];
            add.extend(["--attach", file]);
            if hidden {
                add.push("--hidden");
            }
            let (code, said) = w.run(&add, "The queue grows.\n");
            assert_eq!(code, 1, "{said}");
            assert_eq!(said.matches(" is spent: ").count(), 1, "{said}");
            w.follow(&remedy_of(&said));
            let entry = &w.holding("l/l", "The queue grows.")[0];
            let key = entry.strip_suffix(".md").unwrap();
            let folder = if hidden { ".hidden" } else { "files" };
            let rel = format!("docs/boxes/l/l/{folder}/{key}/trace.log");
            // A file git ignores stays in this checkout: the remove of the temporary worktree
            // would delete it.
            let holder = if hidden { w.here.clone() } else { w.dev() };
            let at = holder.join(&rel);
            assert!(at.is_file(), "{}\n{said}", at.display());
            assert_eq!(git(&w.dev(), &["status", "--porcelain"]), "", "{said}");
            let ignore = git(&w.dev(), &["show", "HEAD:.gitignore"]);
            assert_eq!(ignore.contains(".hidden/"), hidden, "{ignore}");
            if hidden {
                let note = format!("# git ignores {rel}, so it stays in this checkout");
                assert!(said.contains(&note), "{said}");
                let left = git(&w.here, &["status", "--porcelain"]);
                assert_eq!(left, "?? docs/boxes/l/l/.hidden/", "{said}");
            } else {
                w.nothing_left();
            }
        }
    }
}

// mutation: the records a refused flush kept stop the flush that follows the remedy, or commit the
// version of the entry the spent branch had.
#[test]
fn the_records_of_a_refused_flush_neither_stop_nor_commit_later() {
    for linked in [false, true] {
        let w = on_work("commit: batched\n", linked);
        let now = ["l", "now", "retries", r#"{"text": "Next step."}"#];
        let (code, said) = w.run(&now, "");
        assert!(code == 0 && said.contains("pending"), "{said}");
        let add = [
            "l",
            "add",
            "--kind",
            "note",
            "--title",
            "Queue depth",
            "--text",
            "body",
            "-",
        ];
        let (code, said) = w.run(&add, "The queue grows.\n");
        assert!(code == 0 && said.contains("pending"), "{said}");
        w.land();
        let work = git(&w.fx.root, &["rev-parse", "work"]);
        let (code, said) = w.run(&["flush"], "");
        assert_eq!(code, 1, "{said}");
        assert!(said.contains("the next flush drops the records"), "{said}");
        w.follow(&remedy_of(&said));
        assert_eq!(w.holding("l/l", "The queue grows.").len(), 1, "{said}");
        // The text of the edit is not in the records, so the remedy names the verb.
        let (code, said) = w.run_at(&w.dev(), &now, "");
        assert!(code == 0 && said.contains("pending"), "{said}");
        let before = git(&w.dev(), &["rev-parse", "dev"]);
        let (code, said) = w.run_at(&w.dev(), &["flush"], "");
        assert_eq!(code, 0, "{said}");
        assert!(!said.contains("stuck"), "{said}");
        assert_eq!(git(&w.dev(), &["rev-parse", "dev~1"]), before, "{said}");
        let text = git(&w.dev(), &["show", &format!("dev:{RETRIES}")]);
        assert!(text.contains("Only on dev."), "{text}");
        assert_eq!(text.matches("Next step.").count(), 1, "{text}");
        if linked {
            let (code, said) = w.run(&["flush"], "");
            assert_eq!(code, 0, "{said}");
            assert!(!said.contains("stuck"), "{said}");
        }
        assert_eq!(git(&w.dev(), &["rev-parse", "work"]), work, "{said}");
        assert_eq!(git(&w.dev(), &["status", "--porcelain"]), "");
    }
}

// mutation: one write verb prints the line that commits its files on the spent branch.
#[test]
fn no_write_verb_prints_a_commit_line_for_a_spent_branch() {
    for commit in ["", "commit: new-entries\n", "commit: batched\n"] {
        for json in [false, true] {
            let w = on_work(commit, true);
            w.land();
            // The entry the last write leaves is there for the next.
            let writes: [(&[&str], &str, i32); 9] = [
                (
                    &[
                        "l", "add", "--kind", "note", "--title", "A", "--text", "body", "-",
                    ],
                    "b\n",
                    1,
                ),
                (&["l", "now", "retries", "--text", "body", "-"], "n\n", 0),
                (&["l", "edit", "retries", "--title", "Other"], "", 0),
                (&["l", "reaffirm", "2026-11-05-old-rule"], "", 0),
                (
                    &[
                        "l",
                        "supersede",
                        "2026-11-05-old-rule",
                        "--title",
                        "B",
                        "--text",
                        "body",
                        "-",
                    ],
                    "b\n",
                    0,
                ),
                (&["l", "promote", "retries", "--to", "m"], "", 0),
                (
                    &[
                        "m", "add", "--kind", "note", "--title", "C", "--text", "body", "-",
                    ],
                    "c\n",
                    0,
                ),
                (&["s", "end"], "", 0),
                (&["new", "laws", "z"], "", 0),
            ];
            for (args, input, code) in writes {
                let code = if commit.is_empty() && args[1] == "add" {
                    0
                } else {
                    code
                };
                let mut all = args.to_vec();
                if json {
                    all.push("--json");
                }
                let (got, said) = w.run(&all, input);
                assert_eq!(got, code, "{commit}{all:?}: {said}");
                assert!(said.contains(" is spent: "), "{commit}{all:?}: {said}");
                assert_only_on_dev(&w, &said);
                if json {
                    let first = said.lines().next().unwrap();
                    serde_json::from_str::<serde_json::Value>(first).expect(&said);
                }
            }
        }
    }
}

/// No `git commit` of `said` runs at `here`: each one is given the checkout on `dev`.
fn assert_only_on_dev(w: &OnWork, said: &str) {
    let on_dev = format!("git -C {} ", w.fx.root.display());
    let plain = said.replace(&format!("{on_dev}commit"), "");
    assert!(!plain.contains("git commit"), "{said}");
    assert!(!plain.contains("git add"), "{said}");
    assert!(!plain.contains(" commit -m"), "{said}");
}

// mutation: the promotion is not run again on the target, so the files of the source stay behind
// or move from the spent branch's copy; or a text from stdin is put on the printed line.
#[test]
fn a_promotion_whose_source_is_on_the_target_runs_again_there() {
    const FILE: &str = "docs/boxes/l/l/files/2026-11-05-retries/trace.log";
    for linked in [false, true] {
        let w = on_work("", linked);
        // The source has a file on both branches: a box commit, which leaves the branch spent.
        let at = w.here.join(FILE);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, "a trace\n").unwrap();
        git(&w.here, &["add", "-A"]);
        git(&w.here, &["commit", "-q", "-m", "a file of the entry"]);
        w.on_dev(|at| {
            std::fs::create_dir_all(at.join(FILE).parent().unwrap()).unwrap();
            std::fs::write(at.join(FILE), "a trace\n").unwrap();
        });
        w.land();
        let (code, said) = w.run(&["l", "promote", "retries", "--to", "m"], "");
        assert_eq!(code, 0, "{said}");
        let remedy = remedy_of(&said);
        assert!(
            remedy.contains("codescout box l promote 2026-11-05-retries --to m"),
            "{said}"
        );
        assert!(!remedy.contains(" close "), "the promote closes it: {said}");
        w.follow(&remedy);
        let moved = w.holding("m/m", "Only on dev.");
        assert_eq!(moved.len(), 1, "{said}");
        let key = moved[0].strip_suffix(".md").unwrap();
        let at = format!("docs/boxes/m/m/files/{key}/trace.log");
        assert!(w.dev().join(&at).is_file(), "{at}\n{said}");
        assert!(!w.dev().join(FILE).exists(), "{said}");
        let source = std::fs::read_to_string(w.dev().join(RETRIES)).unwrap();
        assert!(source.contains("status: promoted\n"), "{source}");
        if linked {
            w.nothing_left();
        }
    }
    // A text from stdin cannot stand on the line.
    let w = on_work("", false);
    w.land();
    let args = [
        "l", "promote", "retries", "--to", "m", "--text", "body", "-",
    ];
    let (code, said) = w.run(&args, "The promoted text.\n");
    assert_eq!(code, 0, "{said}");
    let remedy = remedy_of(&said);
    assert!(remedy.contains("with the same text"), "{said}");
    assert!(
        !remedy.lines().any(|l| l.starts_with("codescout")),
        "{said}"
    );
}

// mutation: the remedy switches the main checkout to the target, or commits on its branch, or takes
// its uncommitted change along; or the temporary worktree stays listed.
#[test]
fn a_linked_worktree_commits_on_the_target_and_leaves_the_main_checkout_alone() {
    for dirty in [false, true] {
        let w = on_work("commit: new-entries\n", true);
        w.land();
        let main = &w.fx.root;
        git(main, &["checkout", "-q", "-b", "other"]);
        std::fs::write(main.join("code.txt"), "one\nother\nthree\n").unwrap();
        git(main, &["commit", "-q", "-am", "on other"]);
        let heads = |w: &OnWork| {
            (
                git(&w.fx.root, &["rev-parse", "other"]),
                git(&w.fx.root, &["rev-parse", "dev"]),
            )
        };
        let before = heads(&w);
        let listed = git(main, &["worktree", "list", "--porcelain"]);
        if dirty {
            std::fs::write(main.join("code.txt"), "uncommitted\n").unwrap();
        }
        let main_status = git(main, &["status", "--porcelain"]);
        let add = [
            "l",
            "add",
            "--kind",
            "note",
            "--title",
            "Queue depth",
            "--text",
            "body",
            "-",
        ];
        let (code, said) = w.run(&add, "The queue grows.\n");
        assert_eq!(code, 1, "{said}");
        let remedy = remedy_of(&said);
        assert!(!remedy.contains(" switch "), "{remedy}");
        let (ok, ran) = w.try_follow(&remedy);
        assert!(ok, "dirty={dirty}: {remedy}\n{ran}");
        assert_eq!(git(main, &["branch", "--show-current"]), "other");
        assert_eq!(git(main, &["rev-parse", "other"]), before.0, "{remedy}");
        assert_eq!(git(main, &["status", "--porcelain"]), main_status);
        assert_eq!(
            git(main, &["worktree", "list", "--porcelain"]),
            listed,
            "the temporary worktree is gone: {remedy}"
        );
        assert_eq!(git(main, &["rev-parse", "dev~1"]), before.1, "{remedy}");
        let files = w.holding("l/l", "The queue grows.");
        assert_eq!(files.len(), 1, "{remedy}");
        let rel = format!("docs/boxes/l/l/{}", files[0]);
        assert!(!git(&w.dev(), &["log", "-1", "--format=%s", "dev", "--", &rel]).is_empty());
        w.nothing_left();
    }
}

/// Commit on `dev` the move of the collection `m/m` to `q/m`, with its record.
fn move_m_on_dev(w: &OnWork) {
    w.on_dev(|at| {
        let boxes = at.join("docs/boxes");
        std::fs::create_dir_all(boxes.join("q")).unwrap();
        std::fs::write(boxes.join("q/readme.md"), "---\nkind: box\ntitle: q\n---\n").unwrap();
        std::fs::rename(boxes.join("m/m"), boxes.join("q/m")).unwrap();
        std::fs::remove_dir_all(boxes.join("m")).unwrap();
        std::fs::write(
            boxes.join("moves.toml"),
            "[[move]]\nid = \"a\"\nfrom = \"m/m\"\nto = \"q/m\"\ndate = \"2026-12-18\"\n",
        )
        .unwrap();
    });
}

const ATTACHED: &str = "docs/boxes/l/l/files/2026-11-05-retries/x.txt";

// mutation: a file of the entry that git does not hold is removed with the new entry, or left where
// the promotion that runs again does not find it (also when the target moved the source's box).
#[test]
fn a_promotion_takes_a_file_of_the_entry_that_git_does_not_hold() {
    for (linked, moved) in [(false, false), (true, false), (false, true), (true, true)] {
        let w = on_work("", linked);
        w.land();
        if moved {
            move_the_box_on_dev(&w, true);
        }
        let at = w.here.join(ATTACHED);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, "untracked text\n").unwrap();
        let (code, said) = w.run(&["l", "promote", "retries", "--to", "m"], "");
        assert_eq!(code, 0, "{said}");
        let remedy = remedy_of(&said);
        w.follow(&remedy);
        assert_eq!(w.holding("m/m", "Only on dev.").len(), 1, "{remedy}");
        assert_eq!(w.holding("m/m", "untracked text").len(), 1, "{remedy}");
        if linked {
            w.nothing_left();
        }
    }
}

// mutation: a file of the entry with uncommitted changes is removed, or restored over its text, when
// the promotion runs again on the target.
#[test]
fn a_promotion_keeps_the_changes_of_a_file_of_the_entry() {
    for linked in [false, true] {
        let w = on_work("", linked);
        let at = w.here.join(ATTACHED);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, "a trace\n").unwrap();
        git(&w.here, &["add", "-A"]);
        git(&w.here, &["commit", "-q", "-m", "a file of the entry"]);
        w.on_dev(|at| {
            std::fs::create_dir_all(at.join(ATTACHED).parent().unwrap()).unwrap();
            std::fs::write(at.join(ATTACHED), "a trace\n").unwrap();
        });
        w.land();
        std::fs::write(&at, "changed text\n").unwrap();
        let (code, said) = w.run(&["l", "promote", "retries", "--to", "m"], "");
        assert_eq!(code, 0, "{said}");
        let remedy = remedy_of(&said);
        w.follow(&remedy);
        // A path with changes of its own: the files go over as they are, and the source is closed.
        assert!(!remedy.contains(" promote "), "{remedy}");
        let moved = w.holding("m/m", "changed text");
        assert_eq!(moved.len(), 1, "the text is on dev: {remedy}");
        let committed = git(
            &w.dev(),
            &["log", "--format=%s", "-1", "--", "docs/boxes/m/m"],
        );
        assert!(!committed.is_empty(), "{remedy}");
    }
}

// mutation: the target box of a promotion is named as typed, so the promotion that runs again on
// the target finds no box there.
#[test]
fn a_promotion_runs_again_into_the_box_at_its_new_place() {
    let w = on_work("", false);
    w.land();
    move_m_on_dev(&w);
    let (code, said) = w.run(&["l", "promote", "retries", "--to", "m"], "");
    assert_eq!(code, 0, "{said}");
    let remedy = remedy_of(&said);
    assert!(
        remedy.contains(" promote 2026-11-05-retries --to q/m"),
        "{remedy}"
    );
    w.follow(&remedy);
    assert_eq!(w.holding("q/m", "Only on dev.").len(), 1, "{remedy}");
}

// mutation: the reaffirm runs again under a path that is not the one restored, so it is left out.
#[test]
fn a_reaffirm_refused_on_a_spent_branch_is_made_again_on_the_target() {
    for linked in [false, true] {
        let w = on_work("", linked);
        w.land();
        let rel = "docs/boxes/l/l/2026-11-05-old-rule.md";
        let before = git(&w.fx.root, &["show", &format!("dev:{rel}")]);
        let (code, said) = w.run(&["l", "reaffirm", "2026-11-05-old-rule"], "");
        assert_eq!(code, 0, "{said}");
        let remedy = remedy_of(&said);
        assert!(remedy.contains(" reaffirm 2026-11-05-old-rule"), "{remedy}");
        w.follow(&remedy);
        let after = std::fs::read_to_string(w.dev().join(rel)).unwrap();
        assert_ne!(after, before, "{remedy}");
        if linked {
            w.nothing_left();
        }
    }
}

/// Split a `codescout box ...` remedy line into argv tokens (respecting single quotes) after
/// `codescout box `.
fn parse_box_remedy_args(remedy: &str) -> Vec<String> {
    let rest = remedy
        .strip_prefix("codescout box ")
        .unwrap_or_else(|| panic!("expected `codescout box ...` remedy, got: {remedy}"));
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    for ch in rest.chars() {
        match ch {
            '\'' => in_single = !in_single,
            ' ' | '\t' if !in_single => {
                if !cur.is_empty() {
                    args.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    assert!(!in_single, "unclosed quote in remedy: {remedy}");
    if !cur.is_empty() {
        args.push(cur);
    }
    args
}

#[test]
fn kg_remedy_round_trip_executes_and_clears_inverse_token_frontmatter_ref_and_conflict_witnesses() {
    let fx = bare_repo_fixture();
    opt_in_with(&fx, "/.codescout/derived.db*\n");
    let root = &fx.root;

    // Box `a/bugs`: holds `bug-holder` which writes inverse `**Blocks:** [[task-target]]`.
    std::fs::create_dir_all(root.join("docs/boxes/a/bugs")).unwrap();
    std::fs::write(
        root.join("docs/boxes/a/readme.md"),
        "---\nkind: box\ntitle: A\n---\nBox A.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/boxes/a/bugs/readme.md"),
        "---\nkind: collection\ntitle: Bugs\nlifetime: ledger\nentry_kinds: [bug]\n\
         statuses: {open: open, fixed: terminal}\ninitial_status: open\n---\nBugs.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/boxes/a/bugs/bug-holder.md"),
        "---\nentry_kind: bug\ntitle: Bug holder\nstatus: open\nstatus_since: 2026-12-01\n\
         created: 2026-12-01\n---\n## Relations\n\n**Blocks:** [[task-target]]\n",
    )
    .unwrap();

    // Box `c/cases`: target collection for `FrontmatterRef` fields (`case_one` scalar, `case_many` list).
    std::fs::create_dir_all(root.join("docs/boxes/c/cases")).unwrap();
    std::fs::write(
        root.join("docs/boxes/c/readme.md"),
        "---\nkind: box\ntitle: C\n---\nBox C.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/boxes/c/cases/readme.md"),
        "---\nkind: collection\ntitle: Cases\nlifetime: ledger\nentry_kinds: [case]\n\
         statuses: {open: open, done: terminal}\ninitial_status: open\n---\nCases.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/boxes/c/cases/case-valid.md"),
        "---\nentry_kind: case\ntitle: Valid case\nstatus: open\nstatus_since: 2026-12-01\n\
         created: 2026-12-01\n---\nValid.\n",
    )
    .unwrap();

    // Standalone doc `docs/spec-doc.md` defining `## F-1 — one` (so `[[spec-doc:Z-99]]` is an undefined entry token).
    std::fs::create_dir_all(root.join("docs")).unwrap();
    std::fs::write(root.join("docs/spec-doc.md"), "# Spec\n\n## F-1 — one\n").unwrap();

    // Box `b/tasks`: declares `depends_on: {to_types: [task]}` + `case_one` (`ref`) + `case_many` (`ref, many: true`).
    // Holds `task-target` with:
    //   (a) incoming inverse `**Blocks:** [[task-target]]` from `bug-holder` (breaching `depends_on.to_types: [task]`),
    //   (b) broken `**Rests on:** [[spec-doc:Z-99]]` entry token citation,
    //   (c) broken `case_one: case-ghost` AND `case_many: [case-valid, case-ghost]` frontmatter refs,
    //   (d) `**Conflicts with:** [[task-peer]]` active conflict with live `task-peer`!
    std::fs::create_dir_all(root.join("docs/boxes/b/tasks")).unwrap();
    std::fs::write(
        root.join("docs/boxes/b/readme.md"),
        "---\nkind: box\ntitle: B\n---\nBox B.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/boxes/b/tasks/readme.md"),
        "---\nkind: collection\ntitle: Tasks\nlifetime: ledger\nentry_kinds: [task]\n\
         statuses: {open: open, done: terminal}\ninitial_status: open\n\
         fields:\n  case_one: {type: ref, to: cases}\n  case_many: {type: ref, to: cases, many: true}\n\
         relations:\n  depends_on:\n    to_types: [task]\n---\nTasks.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/boxes/b/tasks/task-peer.md"),
        "---\nentry_kind: task\ntitle: Task peer\nstatus: open\nstatus_since: 2026-12-01\n\
         created: 2026-12-01\n---\nPeer.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/boxes/b/tasks/task-target.md"),
        "---\nentry_kind: task\ntitle: Task target\nstatus: open\nstatus_since: 2026-12-01\n\
         created: 2026-12-01\ncase_one: case-ghost\ncase_many: [case-valid, case-ghost]\n---\n\
         ## Relations\n\n\
         **Conflicts with:** [[task-peer]]\n\n\
         **Rests on:** [[spec-doc:Z-99]]\n",
    )
    .unwrap();

    let out = boxed(&fx, &["b/tasks", "check", "--json"]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "expected findings:\n{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let witnesses = report["graph_witnesses"].as_array().unwrap();
    assert_eq!(
        witnesses.len(),
        5,
        "expected all 5 witnesses (inverse shape, broken :Z-99 token, scalar ref, list ref, active conflict): {witnesses:?}"
    );

    // Execute EVERY exact `FailureWitness.remedy` command verbatim through `codescout box ...`!
    for w in witnesses {
        let remedy = w["remedy"].as_str().unwrap();
        let owned_args = parse_box_remedy_args(remedy);
        let arg_refs: Vec<&str> = owned_args.iter().map(String::as_str).collect();
        let run_out = boxed(&fx, &arg_refs);
        assert_eq!(
            run_out.status.code(),
            Some(0),
            "remedy `{remedy}` failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&run_out.stdout),
            String::from_utf8_lossy(&run_out.stderr)
        );
    }

    // Re-run `codescout box b/tasks check --json` (and `a/bugs check --json`): 0 graph witnesses and exit 0!
    for box_key in ["b/tasks", "a/bugs"] {
        let after = boxed(&fx, &[box_key, "check", "--json"]);
        let stdout_str = String::from_utf8_lossy(&after.stdout);
        assert_eq!(
            after.status.code(),
            Some(0),
            "`{box_key}` check must be completely clean after running emitted remedies:\n{stdout_str}"
        );
        let after_json: serde_json::Value = serde_json::from_slice(&after.stdout).unwrap();
        assert_eq!(
            after_json["graph_witnesses"].as_array().unwrap().len(),
            0,
            "{after_json}"
        );
    }
}

fn boxed_stdin_slice2(fx: &Fixture, args: &[&str], input: &str) -> Output {
    use std::io::Write;
    use std::process::Stdio;
    let mut cmd = box_command(fx, &fx.root, None, args);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn slice2_graph_verb_summary_neighbors_and_path_parity_with_retired_python_scripts() {
    let fx = bare_repo_fixture();
    opt_in_with(&fx, "/.codescout/derived.db*\n");
    let root = &fx.root;

    let comp_dir = root.join("docs/boxes/comp/pieces");
    let extra_dir = root.join("docs/boxes/comp/tasks");
    std::fs::create_dir_all(&comp_dir).unwrap();
    std::fs::create_dir_all(&extra_dir).unwrap();
    std::fs::write(
        root.join("docs/boxes/comp/readme.md"),
        "---\nkind: box\ntitle: Comp\n---\nComp.\n",
    )
    .unwrap();
    std::fs::write(
        comp_dir.join("readme.md"),
        "---\nkind: collection\ntitle: Pieces\nlifetime: ledger\nentry_kinds: [fragment, feature]\n\
         statuses: {current: open, superseded: terminal, dropped: terminal}\ninitial_status: current\n\
         relations:\n  provides: {to_types: [feature], to_status: [current]}\n  requires: {to_types: [fragment], to_status: [current]}\n---\nPieces.\n",
    )
    .unwrap();
    std::fs::write(
        extra_dir.join("readme.md"),
        "---\nkind: collection\ntitle: Tasks\nlifetime: ledger\nentry_kinds: [task]\n\
         statuses: {open: open, done: terminal}\ninitial_status: open\n---\nTasks.\n",
    )
    .unwrap();

    let write_piece = |key: &str, kind: &str, title: &str, status: &str, body: &str| {
        std::fs::write(
            comp_dir.join(format!("{key}.md")),
            format!(
                "---\nentry_kind: {kind}\ntitle: {title}\nstatus: {status}\n\
                 status_since: 2026-12-10\ncreated: 2026-12-10\n---\n{body}"
            ),
        )
        .unwrap();
    };

    // Graph nodes covering summary, neighbors, cycles, prose cites, missing/colliding far ends, and title matching.
    write_piece(
        "frag-a",
        "fragment",
        "Verify at the bytes",
        "current",
        "Prose mention of [[note-prose]].\n\n## Relations\n\n**Provides:** [[feat-x]]\n\n**Requires:** [[frag-b]]\n",
    );
    write_piece(
        "frag-b",
        "fragment",
        "Verify",
        "current",
        "## Relations\n\n**Provides:** [[feat-x]]\n\n**Requires:** [[frag-c]]\n",
    );
    write_piece(
        "frag-c",
        "fragment",
        "Step C",
        "current",
        "## Relations\n\n**Requires:** [[frag-d]]\n",
    );
    write_piece("frag-d", "fragment", "Step D", "current", "Leaf D.\n");
    write_piece("feat-x", "feature", "Feature X", "current", "Feature.\n");
    write_piece("note-prose", "fragment", "Prose note", "current", "Note.\n");
    write_piece(
        "frag-dropped",
        "fragment",
        "Dropped fragment",
        "dropped",
        "## Relations\n\n**Provides:** [[feat-x]]\n",
    );
    // Cycle pair + missing/colliding far ends for resilience tests.
    write_piece(
        "cyc-1",
        "fragment",
        "Cycle one",
        "current",
        "## Relations\n\n**Requires:** [[cyc-2]]\n",
    );
    write_piece(
        "cyc-2",
        "fragment",
        "Cycle two",
        "current",
        "## Relations\n\n**Requires:** [[cyc-1]]\n",
    );
    write_piece(
        "with-ghost",
        "fragment",
        "Has ghost and dup",
        "current",
        "## Relations\n\n**Requires:** [[ghost-key]]\n\n**Requires:** [[dup-key]]\n\n**Requires:** [[frag-c]]\n",
    );
    write_piece(
        "iso-node",
        "fragment",
        "Isolated node",
        "current",
        "Alone.\n",
    );
    write_piece("dup-title-1", "fragment", "SameTitle", "current", "One.\n");
    write_piece("dup-title-2", "fragment", "SameTitle", "current", "Two.\n");

    // Colliding key outside boxes so `dup-key` resolves as `KeyCollision` (`NodeStatus::Ambiguous`).
    std::fs::create_dir_all(root.join("docs/d1")).unwrap();
    std::fs::create_dir_all(root.join("docs/d2")).unwrap();
    std::fs::write(root.join("docs/d1/dup-key.md"), "# Dup 1\n").unwrap();
    std::fs::write(root.join("docs/d2/dup-key.md"), "# Dup 2\n").unwrap();

    // Inverse edge in `comp/tasks`: `task-1` writes `**Blocks:** [[task-2]]` -> canonical `task-2 --depends_on--> task-1`.
    std::fs::write(
        extra_dir.join("task-1.md"),
        "---\nentry_kind: task\ntitle: Task one\nstatus: open\nstatus_since: 2026-12-10\ncreated: 2026-12-10\n---\n\
         ## Relations\n\n**Blocks:** [[task-2]]\n",
    )
    .unwrap();
    std::fs::write(
        extra_dir.join("task-2.md"),
        "---\nentry_kind: task\ntitle: Task two\nstatus: open\nstatus_since: 2026-12-10\ncreated: 2026-12-10\n---\nTwo.\n",
    )
    .unwrap();
    commit_all(&fx);

    // 1. Mode A (Summary): live out-edges only; dropped entry and untyped prose citation excluded.
    let sum = boxed(&fx, &["comp/pieces", "graph"]);
    let sum_txt = text(&sum.stdout);
    assert_eq!(sum.status.code(), Some(0), "{sum_txt}");
    assert!(sum_txt.starts_with("graph: comp/pieces: "), "{sum_txt}");
    assert!(
        sum_txt.contains("frag-a --provides--> feat-x\n"),
        "{sum_txt}"
    );
    assert!(
        sum_txt.contains("frag-a --requires--> frag-b\n"),
        "{sum_txt}"
    );
    assert!(
        !sum_txt.contains("frag-dropped"),
        "dropped entry must not appear: {sum_txt}"
    );
    assert!(
        !sum_txt.contains("--cites-->"),
        "prose cite excluded by default: {sum_txt}"
    );

    // Multi-collection box summary (`codescout box comp graph`) and root JSON summary.
    let box_sum = boxed(&fx, &["comp", "graph", "--json"]);
    assert_eq!(box_sum.status.code(), Some(0), "{}", text(&box_sum.stdout));
    let bsv: serde_json::Value = serde_json::from_slice(&box_sum.stdout).unwrap();
    assert_eq!(bsv["schema_version"], 2, "{bsv}");
    assert_eq!(bsv["mode"], "summary", "{bsv}");
    assert_eq!(bsv["scope"], "comp", "{bsv}");
    assert!(
        bsv["edges"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["src"] == "task-2" && e["rel"] == "depends_on" && e["dst"] == "task-1"),
        "inverse `Blocks` normalized to `task-2 --depends_on--> task-1`: {bsv}"
    );

    // Keyless `codescout box graph` and `codescout box graph --json` succeed on an initialized
    // repository with collections and NO `runtime/runtime` root ledger!
    assert!(
        !root.join("docs/boxes/runtime").exists(),
        "precondition: no runtime/runtime root ledger exists"
    );
    let root_graph_txt = boxed(&fx, &["graph"]);
    assert_eq!(
        root_graph_txt.status.code(),
        Some(0),
        "{}",
        text(&root_graph_txt.stdout)
    );
    assert!(
        text(&root_graph_txt.stdout).contains("graph: every box:"),
        "{}",
        text(&root_graph_txt.stdout)
    );
    let root_graph_json = boxed(&fx, &["graph", "--json"]);
    assert_eq!(
        root_graph_json.status.code(),
        Some(0),
        "{}",
        text(&root_graph_json.stdout)
    );
    let rgv: serde_json::Value = serde_json::from_slice(&root_graph_json.stdout).unwrap();
    assert_eq!(rgv["schema_version"], 2, "{rgv}");
    assert_eq!(rgv["mode"], "summary", "{rgv}");
    assert!(rgv["scope"].is_null(), "{rgv}");

    // 2. Mode B (Neighborhood BFS): default `--both` depth 1, `--out --depth 2`, `--in --depth 3`, `--rel any`.
    let nb_default = boxed(&fx, &["comp/pieces", "graph", "frag-b"]);
    let nb_txt = text(&nb_default.stdout);
    assert_eq!(nb_default.status.code(), Some(0), "{nb_txt}");
    assert!(nb_txt.contains("frag-b --provides--> feat-x\n"), "{nb_txt}");
    assert!(nb_txt.contains("frag-b --requires--> frag-c\n"), "{nb_txt}");
    assert!(nb_txt.contains("frag-a --requires--> frag-b\n"), "{nb_txt}");
    assert!(!nb_txt.contains("frag-c --requires--> frag-d"), "{nb_txt}");

    let nb_out2 = boxed(
        &fx,
        &["comp/pieces", "graph", "frag-a", "--out", "--depth", "2"],
    );
    let nb_out2_txt = text(&nb_out2.stdout);
    assert_eq!(nb_out2.status.code(), Some(0), "{nb_out2_txt}");
    assert!(
        nb_out2_txt.contains("frag-a --requires--> frag-b\n"),
        "{nb_out2_txt}"
    );
    assert!(
        nb_out2_txt.contains("frag-b --requires--> frag-c\n"),
        "{nb_out2_txt}"
    );
    assert!(
        !nb_out2_txt.contains("frag-c --requires--> frag-d"),
        "{nb_out2_txt}"
    );

    let nb_in3 = boxed(
        &fx,
        &["comp/pieces", "graph", "frag-d", "--in", "--depth", "3"],
    );
    let nb_in3_txt = text(&nb_in3.stdout);
    assert_eq!(nb_in3.status.code(), Some(0), "{nb_in3_txt}");
    for expected in [
        "frag-c --requires--> frag-d",
        "frag-b --requires--> frag-c",
        "frag-a --requires--> frag-b",
    ] {
        assert!(nb_in3_txt.contains(expected), "{nb_in3_txt}");
    }

    // Prose citation appears with `--rel any`; `--rel provides` excludes `requires`.
    let nb_any = boxed(&fx, &["comp/pieces", "graph", "frag-a", "--rel", "any"]);
    assert!(
        text(&nb_any.stdout).contains("frag-a --cites--> note-prose"),
        "{}",
        text(&nb_any.stdout)
    );
    let nb_prov = boxed(
        &fx,
        &["comp/pieces", "graph", "frag-a", "--rel", "provides"],
    );
    let nb_prov_txt = text(&nb_prov.stdout);
    assert!(
        nb_prov_txt.contains("frag-a --provides--> feat-x")
            && !nb_prov_txt.contains("--requires-->"),
        "{nb_prov_txt}"
    );

    // Inverse `--rel blocks` normalizes to canonical `depends_on` with a note.
    let nb_inv = boxed(&fx, &["comp/tasks", "graph", "task-2", "--rel", "blocks"]);
    let nb_inv_txt = text(&nb_inv.stdout);
    assert_eq!(nb_inv.status.code(), Some(0), "{nb_inv_txt}");
    assert!(
        nb_inv_txt.contains("task-2 --depends_on--> task-1"),
        "{nb_inv_txt}"
    );
    assert!(
        nb_inv_txt.contains("note: read `--rel blocks` as canonical relation `depends_on`"),
        "{nb_inv_txt}"
    );

    // Cycle is walked once with no infinite loop; multiple direction flags emit the walking-both note.
    let cyc = boxed(&fx, &["comp/pieces", "graph", "cyc-1", "--depth", "5"]);
    let cyc_txt = text(&cyc.stdout);
    let cyc_lines: Vec<&str> = cyc_txt
        .lines()
        .filter(|l| l.contains("--requires-->"))
        .collect();
    assert_eq!(cyc_lines.len(), 2, "{cyc_lines:?}");

    let multi_dir = boxed(&fx, &["comp/pieces", "graph", "frag-b", "--in", "--out"]);
    let multi_txt = text(&multi_dir.stdout);
    assert!(
        multi_txt.starts_with(
            "more than one of --in, --out, --both was given: walking both directions\n"
        ),
        "{multi_txt}"
    );

    // Negative result names direction, rels, and depth; missing/ambiguous far ends do not fail the walk.
    let iso = boxed(&fx, &["comp/pieces", "graph", "iso-node"]);
    assert_eq!(
        text(&iso.stdout).trim(),
        "no edges of iso-node (direction both, rels typed, depth 1)"
    );
    let ghost = boxed(&fx, &["comp/pieces", "graph", "with-ghost", "--depth", "2"]);
    let ghost_txt = text(&ghost.stdout);
    assert_eq!(ghost.status.code(), Some(0), "{ghost_txt}");
    assert!(
        ghost_txt.contains("ghost-key: (not in the index)"),
        "{ghost_txt}"
    );
    assert!(
        ghost_txt.contains("dup-key: (cannot be read:"),
        "{ghost_txt}"
    );
    assert!(
        ghost_txt.contains("frag-c --requires--> frag-d"),
        "{ghost_txt}"
    );

    // Title-word matching: exact whole title `"Verify"` beats `"Verify at the bytes"`; phrase `"verify at"` matches `frag-a`; duplicate whole title refuses.
    let exact_title = boxed(&fx, &["comp/pieces", "graph", "verify"]);
    assert!(
        text(&exact_title.stdout).starts_with("graph of frag-b (matched \"verify\")\n"),
        "{}",
        text(&exact_title.stdout)
    );
    let phrase_title = boxed(&fx, &["comp/pieces", "graph", "verify at"]);
    assert!(
        text(&phrase_title.stdout).starts_with("graph of frag-a (matched \"verify at\")\n"),
        "{}",
        text(&phrase_title.stdout)
    );
    let ambig = boxed(&fx, &["comp/pieces", "graph", "sametitle"]);
    assert_eq!(ambig.status.code(), Some(2), "{}", text(&ambig.stdout));
    assert!(
        text(&ambig.stdout).contains("matches 2 entries"),
        "{}",
        text(&ambig.stdout)
    );
    let unknown = boxed(&fx, &["comp/pieces", "graph", "zz-nonexistent"]);
    assert_eq!(unknown.status.code(), Some(2));
    for bad_depth in ["0", "6"] {
        let bad = boxed(
            &fx,
            &["comp/pieces", "graph", "frag-a", "--depth", bad_depth],
        );
        assert_eq!(bad.status.code(), Some(2));
    }

    // 3. Mode C (Shortest Path `--to <dst>`): bidirectional hop arrows, shortest path, 0 hops, depth bounds 1..=10, title resolution, JSON.
    let bidir = boxed(
        &fx,
        &[
            "comp/pieces",
            "graph",
            "frag-a",
            "--to",
            "frag-b",
            "--rel",
            "provides",
        ],
    );
    let bidir_txt = text(&bidir.stdout);
    let bidir_lines: Vec<&str> = bidir_txt.lines().collect();
    assert_eq!(
        &bidir_lines[..2],
        &["frag-a --provides--> feat-x", "feat-x <--provides-- frag-b"],
        "{bidir_lines:?}"
    );

    let zero_hop = boxed(&fx, &["comp/pieces", "graph", "frag-a", "--to", "frag-a"]);
    assert_eq!(text(&zero_hop.stdout).trim(), "frag-a is frag-a (0 hops)");

    let too_short = boxed(
        &fx,
        &[
            "comp/pieces",
            "graph",
            "frag-a",
            "--to",
            "frag-c",
            "--depth",
            "1",
            "--rel",
            "requires",
        ],
    );
    assert!(
        text(&too_short.stdout).contains("no path between frag-a and frag-c within 1 hops"),
        "{}",
        text(&too_short.stdout)
    );

    let matched_path = boxed(
        &fx,
        &[
            "comp/pieces",
            "graph",
            "verify at",
            "--to",
            "frag-c",
            "--rel",
            "requires",
        ],
    );
    let mp_txt = text(&matched_path.stdout);
    assert!(
        mp_txt.starts_with("path from frag-a (matched \"verify at\")\n"),
        "{mp_txt}"
    );
    assert!(
        mp_txt.contains("frag-a --requires--> frag-b\nfrag-b --requires--> frag-c\n"),
        "{mp_txt}"
    );

    for bad_depth in ["0", "11"] {
        let bad = boxed(
            &fx,
            &[
                "comp/pieces",
                "graph",
                "frag-a",
                "--to",
                "frag-c",
                "--depth",
                bad_depth,
            ],
        );
        assert_eq!(bad.status.code(), Some(2));
    }

    let path_json = boxed(
        &fx,
        &[
            "comp/pieces",
            "graph",
            "frag-a",
            "--to",
            "frag-c",
            "--rel",
            "requires",
            "--json",
        ],
    );
    assert_eq!(path_json.status.code(), Some(0));
    let pjv: serde_json::Value = serde_json::from_slice(&path_json.stdout).unwrap();
    assert_eq!(pjv["schema_version"], 2);
    assert_eq!(pjv["mode"], "path");
    assert_eq!(pjv["found"], true);
    assert_eq!(pjv["hops"].as_array().unwrap().len(), 2);
}

#[test]
fn slice2_graph_verb_enforces_200_entry_budget_in_summary_neighbors_and_path() {
    let fx = bare_repo_fixture();
    opt_in_with(&fx, "/.codescout/derived.db*\n");
    let col = fx.root.join("docs/boxes/big/graphcol");
    std::fs::create_dir_all(&col).unwrap();
    std::fs::write(
        fx.root.join("docs/boxes/big/readme.md"),
        "---\nkind: box\ntitle: Big\n---\nBig.\n",
    )
    .unwrap();
    std::fs::write(
        col.join("readme.md"),
        "---\nkind: collection\ntitle: GraphCol\nlifetime: ledger\nentry_kinds: [node]\n\
         statuses: {open: open, done: terminal}\ninitial_status: open\n---\nNodes.\n",
    )
    .unwrap();
    for i in 0..215 {
        let next = if i + 1 < 215 {
            format!("## Relations\n\n**Depends on:** [[node-{:03}]]\n", i + 1)
        } else {
            String::from("Tail.\n")
        };
        std::fs::write(
            col.join(format!("node-{i:03}.md")),
            format!(
                "---\nentry_kind: node\ntitle: Node {i:03}\nstatus: open\n\
                 status_since: 2026-12-10\ncreated: 2026-12-10\n---\n{next}"
            ),
        )
        .unwrap();
    }
    std::fs::write(
        col.join("hub.md"),
        {
            let mut s = String::from(
                "---\nentry_kind: node\ntitle: Hub\nstatus: open\nstatus_since: 2026-12-10\ncreated: 2026-12-10\n---\n## Relations\n\n",
            );
            for i in 0..210 {
                s.push_str(&format!("**Relates to:** [[node-{i:03}]]\n\n"));
            }
            s
        },
    )
    .unwrap();
    std::fs::write(
        col.join("far-away.md"),
        "---\nentry_kind: node\ntitle: Far away\nstatus: open\nstatus_since: 2026-12-10\ncreated: 2026-12-10\n---\nFar.\n",
    )
    .unwrap();
    commit_all(&fx);

    let sum = boxed(&fx, &["big/graphcol", "graph"]);
    assert!(
        text(&sum.stdout).contains("stopped after reading 200 entries; narrow --rel or --depth"),
        "{}",
        text(&sum.stdout)
    );

    let nb = boxed(&fx, &["big/graphcol", "graph", "hub", "--out"]);
    assert!(
        text(&nb.stdout).contains("stopped after reading 200 entries; narrow --rel or --depth"),
        "{}",
        text(&nb.stdout)
    );

    let p = boxed(&fx, &["big/graphcol", "graph", "hub", "--to", "far-away"]);
    let p_txt = text(&p.stdout);
    assert!(
        p_txt.contains("stopped after reading 200 entries") && !p_txt.contains("no path between"),
        "{p_txt}"
    );
}

#[test]
fn slice2_cross_box_judged_anchor_clash_hard_gate_escapes_and_write_shortlist() {
    let fx = bare_repo_fixture();
    opt_in_with(&fx, "/.codescout/derived.db*\n");
    let root = &fx.root;
    git(root, &["config", "user.name", "t"]);
    git(root, &["config", "user.email", "t@example.com"]);

    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("src/engine.rs"),
        "pub fn dispatch() -> u32 {\n    1\n}\n\npub fn helper() -> u32 {\n    2\n}\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("docs")).unwrap();
    std::fs::write(
        root.join("docs/guide.md"),
        "<!-- @seg intro -->\nAlways verify facts.\n<!-- @end intro -->\n",
    )
    .unwrap();
    commit_all(&fx);

    // Create `knowledge/laws` (`type: law`), `knowledge/adr` (`type: decision`), `work/tasks` (`type: task`), and `ce/comp` (`shared_anchor_kinds: [fragment]`).
    assert_eq!(
        boxed(&fx, &["new", "laws", "--title", "Laws"])
            .status
            .code(),
        Some(0)
    );
    assert_eq!(
        boxed(&fx, &["new", "adr", "--title", "ADR"]).status.code(),
        Some(0)
    );
    assert_eq!(
        boxed(&fx, &["new", "residuals", "work/tasks", "--title", "Tasks"])
            .status
            .code(),
        Some(0)
    );
    std::fs::create_dir_all(root.join("docs/boxes/ce/comp")).unwrap();
    std::fs::write(
        root.join("docs/boxes/ce/readme.md"),
        "---\nkind: box\ntitle: CE\n---\nCE.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/boxes/ce/comp/readme.md"),
        "---\nkind: collection\ntitle: Comp\nlifetime: ledger\nentry_kinds: [fragment]\n\
         anchored_kinds: [fragment]\njudged_kinds: [fragment]\nshared_anchor_kinds: [fragment]\n\
         statuses: {current: open, dropped: terminal}\ninitial_status: current\n---\nComp.\n",
    )
    .unwrap();
    commit_all(&fx);

    // File an `in-force` law in `knowledge/laws` anchored on `src/engine.rs#dispatch@signature`.
    let law_add = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/laws",
            "add",
            "--kind",
            "law",
            "--title",
            "Enforce deterministic SQLite WAL dispatch lock ordering",
            "--anchor",
            "src/engine.rs#dispatch@signature",
            "--text",
            "body",
            "-",
        ],
        "Every SQLite WAL dispatch call acquires locks in deterministic canonical order.\n",
    );
    assert_eq!(law_add.status.code(), Some(0), "{}", text(&law_add.stdout));
    let law_key = serde_json::from_slice::<serde_json::Value>(&law_add.stdout).unwrap()["key"]
        .as_str()
        .unwrap()
        .to_owned();

    // File an open task on the same domain so `candidate_links` also has an associative hit.
    let task_add = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "work/tasks",
            "add",
            "--kind",
            "task",
            "--title",
            "Audit SQLite WAL dispatch lock ordering benchmarks",
            "--text",
            "body",
            "-",
        ],
        "Measure SQLite WAL dispatch lock ordering latency under contention.\n",
    );
    assert_eq!(
        task_add.status.code(),
        Some(0),
        "{}",
        text(&task_add.stdout)
    );
    let commit_if_dirty = |fx: &Fixture| {
        if !git(&fx.root, &["status", "--porcelain"]).trim().is_empty() {
            commit_all(fx);
        }
    };
    let task_key = serde_json::from_slice::<serde_json::Value>(&task_add.stdout).unwrap()["key"]
        .as_str()
        .unwrap()
        .to_owned();
    commit_if_dirty(&fx);

    // 1. Cross-box judged anchor clash on `src/engine.rs#dispatch` (overlapping `@signature`) MUST refuse (exit 2)!
    let clash = boxed_stdin_slice2(
        &fx,
        &[
            "knowledge/adr",
            "add",
            "--kind",
            "decision",
            "--title",
            "Dispatch without lock ordering",
            "--anchor",
            "src/engine.rs#dispatch",
            "--text",
            "body",
            "-",
        ],
        "Try skipping lock order.\n",
    );
    let clash_txt = text(&clash.stdout);
    assert_eq!(clash.status.code(), Some(2), "{clash_txt}");
    assert!(
        clash_txt.contains(&law_key) && clash_txt.contains("knowledge/laws"),
        "{clash_txt}"
    );
    assert!(
        !clash_txt.contains(&format!("supersede {law_key}"))
            && clash_txt.contains("codescout box knowledge/adr add --status proposed --conflicts-with")
            && clash_txt.contains("--distinct-from"),
        "clashing against a non-decision `law` must name concrete `knowledge/adr` remedies and not suggest `supersede <law>`: {clash_txt}"
    );

    // 2. Escape 2: `--status proposed --conflicts-with <law_key>` succeeds!
    let prop = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--kind",
            "decision",
            "--status",
            "proposed",
            "--conflicts-with",
            &law_key,
            "--title",
            "Proposal: optimistic lock-free dispatch",
            "--anchor",
            "src/engine.rs#dispatch",
            "--text",
            "body",
            "-",
        ],
        "Competing proposal on dispatch.\n",
    );
    assert_eq!(prop.status.code(), Some(0), "{}", text(&prop.stdout));
    let prop_key = serde_json::from_slice::<serde_json::Value>(&prop.stdout).unwrap()["key"]
        .as_str()
        .unwrap()
        .to_owned();
    commit_if_dirty(&fx);

    // Trying to accept `prop_key` while removing `conflicts_with` (`--status accepted --unrel conflicts_with=<law_key>`) is refused by the cross-box anchor-clash gate!
    let loophole = boxed(
        &fx,
        &[
            "knowledge/adr",
            "edit",
            &prop_key,
            "--status",
            "accepted",
            "--unrel",
            &format!("conflicts_with={law_key}"),
        ],
    );
    assert_eq!(
        loophole.status.code(),
        Some(2),
        "{}",
        text(&loophole.stdout)
    );
    assert!(
        text(&loophole.stdout).contains(&law_key),
        "{}",
        text(&loophole.stdout)
    );

    // `adopt <prop_key>` (rewritten to `close <prop_key> adopted`) and `close <prop_key> adopted`
    // MUST also be refused (exit 2, nothing written) by `box_close_with`'s judged in-force gate!
    let prop_disk_path = root.join(format!("docs/boxes/knowledge/adr/{prop_key}.md"));
    let prop_before_adopt = std::fs::read(&prop_disk_path).unwrap();
    for adopt_args in [
        &["knowledge/adr", "adopt", prop_key.as_str()][..],
        &["knowledge/adr", "close", prop_key.as_str(), "adopted"][..],
    ] {
        let adopt_out = boxed(&fx, adopt_args);
        assert_eq!(
            adopt_out.status.code(),
            Some(2),
            "adopt/close adopted must refuse clashing/conflicting proposal: {}",
            text(&adopt_out.stdout)
        );
        assert_eq!(
            std::fs::read(&prop_disk_path).unwrap(),
            prop_before_adopt,
            "refused adopt must leave proposal file byte-identical"
        );
    }
    // Even without anchor overlap, `adopt` on a proposal carrying an unresolved `conflicts_with`
    // against an in-force rule is refused by `validate_close_into_in_force` (`conflict.active_conflict`)!
    let unanchored_prop = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--kind",
            "decision",
            "--status",
            "proposed",
            "--conflicts-with",
            &law_key,
            "--title",
            "Unanchored conflicting proposal",
            "--text",
            "body",
            "-",
        ],
        "Conflicts without anchors.\n",
    );
    assert_eq!(unanchored_prop.status.code(), Some(0));
    let uprop_key = serde_json::from_slice::<serde_json::Value>(&unanchored_prop.stdout).unwrap()
        ["key"]
        .as_str()
        .unwrap()
        .to_owned();
    commit_if_dirty(&fx);
    let uprop_adopt = boxed(&fx, &["knowledge/adr", "adopt", &uprop_key]);
    assert_eq!(
        uprop_adopt.status.code(),
        Some(2),
        "adopt on unanchored conflicting proposal must fail `conflict.active_conflict`: {}",
        text(&uprop_adopt.stdout)
    );
    assert!(
        text(&uprop_adopt.stdout).contains("conflict.active_conflict"),
        "{}",
        text(&uprop_adopt.stdout)
    );

    // 3. Escape 3: `--distinct-from <law_key>` succeeds AND persists `**Relates to:** [[<law_key>]]` so later `reaffirm` remembers orthogonality!
    let orth = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--kind",
            "decision",
            "--distinct-from",
            &law_key,
            "--title",
            "Orthogonal telemetry span on dispatch",
            "--anchor",
            "src/engine.rs#dispatch",
            "--text",
            "body",
            "-",
        ],
        "Emit a tracing span around dispatch.\n",
    );
    assert_eq!(orth.status.code(), Some(0), "{}", text(&orth.stdout));
    let orth_json: serde_json::Value = serde_json::from_slice(&orth.stdout).unwrap();
    let orth_key = orth_json["key"].as_str().unwrap().to_owned();
    let orth_body =
        std::fs::read_to_string(root.join(orth_json["path"].as_str().unwrap())).unwrap();
    assert!(
        orth_body.contains(&format!("**Relates to:** [[{law_key}]]")),
        "orthogonality relation must be persisted on disk:\n{orth_body}"
    );
    commit_if_dirty(&fx);

    // Reaffirming `orth_key` without repeating `--distinct-from` succeeds!
    let reaff_ok = boxed(&fx, &["knowledge/adr", "reaffirm", &orth_key]);
    assert_eq!(
        reaff_ok.status.code(),
        Some(0),
        "{}",
        text(&reaff_ok.stdout)
    );
    commit_if_dirty(&fx);

    // Superseding `orth_key` (whose anchor `src/engine.rs#dispatch` is ALSO held orthogonally by
    // cross-box `law_key`): without `--distinct-from`, `supersede` refuses with a concrete
    // `codescout box knowledge/adr supersede <orth_key> --distinct-from <law_key>` remedy;
    // with `--distinct-from <law_key>`, `supersede` succeeds and persists `**Relates to:** [[<law_key>]]`!
    let sup_clash = boxed_stdin_slice2(
        &fx,
        &[
            "knowledge/adr",
            "supersede",
            &orth_key,
            "--title",
            "Orthogonal telemetry span v2",
            "--anchor",
            "src/engine.rs#dispatch",
            "--text",
            "body",
            "-",
        ],
        "Telemetry span v2.\n",
    );
    let sup_clash_txt = text(&sup_clash.stdout);
    assert_eq!(sup_clash.status.code(), Some(2), "{sup_clash_txt}");
    assert!(
        sup_clash_txt.contains(&format!(
            "codescout box knowledge/adr supersede {orth_key} --distinct-from {law_key}"
        )),
        "supersede NearDuplicate hint must name concrete box, old key, and `--distinct-from`: {sup_clash_txt}"
    );
    let sup_orth_ok = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/adr",
            "supersede",
            &orth_key,
            "--distinct-from",
            &law_key,
            "--title",
            "Orthogonal telemetry span v2",
            "--anchor",
            "src/engine.rs#dispatch",
            "--text",
            "body",
            "-",
        ],
        "Telemetry span v2.\n",
    );
    assert_eq!(
        sup_orth_ok.status.code(),
        Some(0),
        "{}",
        text(&sup_orth_ok.stdout)
    );
    let sup_orth_json: serde_json::Value = serde_json::from_slice(&sup_orth_ok.stdout).unwrap();
    let sup_orth_body =
        std::fs::read_to_string(root.join(sup_orth_json["path"].as_str().unwrap())).unwrap();
    assert!(
        sup_orth_body.contains(&format!("**Relates to:** [[{law_key}]]")),
        "supersede `--distinct-from` must persist orthogonality:\n{sup_orth_body}"
    );
    commit_if_dirty(&fx);

    // 4. Write-time shortlist (`possible_conflicts` + `candidate_links`) on a non-clashing same-file symbol (`src/engine.rs#helper`), and silence on an unrelated note!
    let helper_adr = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--kind",
            "decision",
            "--title",
            "Helper SQLite WAL dispatch lock ordering retry",
            "--anchor",
            "src/engine.rs#helper",
            "--text",
            "body",
            "-",
        ],
        "Helper retries SQLite WAL dispatch lock ordering.\n",
    );
    assert_eq!(
        helper_adr.status.code(),
        Some(0),
        "{}",
        text(&helper_adr.stdout)
    );
    let hj: serde_json::Value = serde_json::from_slice(&helper_adr.stdout).unwrap();
    let p_conf = hj["possible_conflicts"]
        .as_array()
        .expect("possible_conflicts present");
    assert!(
        p_conf
            .iter()
            .any(|c| c["key"] == law_key && c["collection"] == "knowledge/laws"),
        "{hj}"
    );
    let c_links = hj["candidate_links"]
        .as_array()
        .expect("candidate_links present");
    assert!(
        c_links
            .iter()
            .any(|c| c["key"] == task_key && c["collection"] == "work/tasks"),
        "{hj}"
    );
    let helper_key = hj["key"].as_str().unwrap().to_owned();
    commit_if_dirty(&fx);

    // Escape 1 (`supersede`): superseding `helper_key` on `src/engine.rs#helper` succeeds!
    let sup = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/adr",
            "supersede",
            &helper_key,
            "--title",
            "Updated helper retry rule",
            "--anchor",
            "src/engine.rs#helper",
            "--text",
            "body",
            "-",
        ],
        "Updated helper retries SQLite WAL dispatch lock ordering.\n",
    );
    assert_eq!(sup.status.code(), Some(0), "{}", text(&sup.stdout));
    let sup_helper_key = serde_json::from_slice::<serde_json::Value>(&sup.stdout).unwrap()["key"]
        .as_str()
        .unwrap()
        .to_owned();
    commit_if_dirty(&fx);

    // `reaffirm` shortlist + concrete `reaffirm` NearDuplicate remedy round-trip:
    // 1) Reaffirming `sup_helper_key` on its own `src/engine.rs#helper` anchor emits `possible_conflicts` and `candidate_links`!
    let reaff_shortlist = boxed(
        &fx,
        &[
            "--json",
            "knowledge/adr",
            "reaffirm",
            &sup_helper_key,
            "--anchor",
            "src/engine.rs#helper",
        ],
    );
    assert_eq!(
        reaff_shortlist.status.code(),
        Some(0),
        "{}",
        text(&reaff_shortlist.stdout)
    );
    let rsj: serde_json::Value = serde_json::from_slice(&reaff_shortlist.stdout).unwrap();
    assert!(
        rsj["possible_conflicts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["key"] == law_key),
        "reaffirm must surface possible_conflicts: {rsj}"
    );
    assert!(
        rsj["candidate_links"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["key"] == task_key),
        "reaffirm must surface candidate_links: {rsj}"
    );
    commit_if_dirty(&fx);

    // 2) Reaffirming `sup_helper_key` onto clashing `src/engine.rs#dispatch` emits a concrete
    //    `codescout box knowledge/adr reaffirm <key> --distinct-from ...` remedy (without bogus `--status proposed` or JSON)!
    let reaff_clash = boxed(
        &fx,
        &[
            "knowledge/adr",
            "reaffirm",
            &sup_helper_key,
            "--anchor",
            "src/engine.rs#dispatch",
        ],
    );
    let rc_txt = text(&reaff_clash.stdout);
    assert_eq!(reaff_clash.status.code(), Some(2), "{rc_txt}");
    assert!(
        rc_txt.contains(&format!(
            "codescout box knowledge/adr reaffirm {sup_helper_key} --distinct-from"
        )) && !rc_txt.contains("--status proposed")
            && !rc_txt.contains("distinct_from\":"),
        "reaffirm NearDuplicate hint must be strictly valid for `reaffirm`: {rc_txt}"
    );

    // Unrelated task write stays quiet (no `possible_conflicts` or `candidate_links`).
    let quiet = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "work/tasks",
            "add",
            "--kind",
            "task",
            "--title",
            "Polish CSS button border radius",
            "--text",
            "body",
            "-",
        ],
        "Adjust CSS border radius in dark theme.\n",
    );
    assert_eq!(quiet.status.code(), Some(0));
    let qj: serde_json::Value = serde_json::from_slice(&quiet.stdout).unwrap();
    assert!(
        qj.get("possible_conflicts").is_none() && qj.get("candidate_links").is_none(),
        "{qj}"
    );

    // 5. Same-box `shared_anchor_kinds` allows two fragments in `ce/comp` to share `docs/guide.md#@intro`, while cross-box ADR clashing on `docs/guide.md#@intro` is refused!
    for idx in [1, 2] {
        let f_add = boxed_stdin_slice2(
            &fx,
            &[
                "ce/comp",
                "add",
                "--kind",
                "fragment",
                "--title",
                &format!("Intro fragment {idx}"),
                "--anchor",
                "docs/guide.md#@intro",
                "--text",
                "body",
                "-",
            ],
            "Fragment.\n",
        );
        assert_eq!(f_add.status.code(), Some(0), "{}", text(&f_add.stdout));
        commit_if_dirty(&fx);
    }
    // Descriptive `ce/comp` (`fragment`) emits soft `possible_conflicts:` without hard-blocking an ADR.
    let cross_frag_soft = boxed_stdin_slice2(
        &fx,
        &[
            "knowledge/adr",
            "add",
            "--kind",
            "decision",
            "--title",
            "ADR alongside intro fragment",
            "--anchor",
            "docs/guide.md#@intro",
            "--text",
            "body",
            "-",
        ],
        "Descriptive fragments advise via possible_conflicts without hard-blocking ADRs.\n",
    );
    assert_eq!(
        cross_frag_soft.status.code(),
        Some(0),
        "descriptive fragment must not falsely hard-block ADR: {}",
        text(&cross_frag_soft.stdout)
    );
    assert!(
        text(&cross_frag_soft.stdout).contains("possible_conflicts:"),
        "expected soft possible_conflicts advisory for overlapping fragment: {}",
        text(&cross_frag_soft.stdout)
    );
    commit_if_dirty(&fx);

    // Normative `shared_anchor_kinds: [law]` allows same-box laws, while still hard-blocking cross-box clashes.
    std::fs::create_dir_all(root.join("docs/boxes/ce/shared-laws")).unwrap();
    std::fs::write(
        root.join("docs/boxes/ce/shared-laws/readme.md"),
        "---\nkind: collection\ntitle: Shared Laws\nlifetime: ledger\n\
         entry_kinds: [law]\nanchored_kinds: [law]\njudged_kinds: [law]\n\
         shared_anchor_kinds: [law]\n\
         statuses: {in-force: open, proposed: open, superseded: terminal, dropped: terminal}\n\
         initial_status: in-force\n---\nShared laws.\n",
    )
    .unwrap();
    commit_if_dirty(&fx);
    for idx in [1, 2] {
        let l_add = boxed_stdin_slice2(
            &fx,
            &[
                "ce/shared-laws",
                "add",
                "--kind",
                "law",
                "--title",
                &format!("Shared law {idx}"),
                "--anchor",
                "docs/guide.md#@intro",
                "--text",
                "body",
                "-",
            ],
            "Normative law clashing with cross-box ADR.\n",
        );
        assert_eq!(
            l_add.status.code(),
            Some(2),
            "shared_anchor_kinds in ce/shared-laws must not disable cross-box normative clash gate (attempt {idx}): {}",
            text(&l_add.stdout)
        );
    }
}

#[test]
fn slice2_decisions_judged_proposed_separation_active_conflicts_and_multihop_suspect() {
    let fx = bare_repo_fixture();
    opt_in_with(&fx, "/.codescout/derived.db*\n");
    let root = &fx.root;
    git(root, &["config", "user.name", "t"]);
    git(root, &["config", "user.email", "t@example.com"]);

    std::fs::create_dir_all(root.join("src")).unwrap();
    let code_v1 = "pub fn boot() -> u32 {\n    10\n}\n";
    std::fs::write(root.join("src/boot.rs"), code_v1).unwrap();
    commit_all(&fx);

    assert_eq!(
        boxed(&fx, &["new", "adr", "--title", "ADR"]).status.code(),
        Some(0)
    );
    assert_eq!(
        boxed(&fx, &["new", "laws", "--title", "Laws"])
            .status
            .code(),
        Some(0)
    );
    // Stream collection holding a staging decision (`scope == "staging"`).
    std::fs::create_dir_all(root.join("docs/boxes/streams/run1")).unwrap();
    std::fs::write(
        root.join("docs/boxes/streams/readme.md"),
        "---\nkind: box\ntitle: Streams\n---\nStreams.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/boxes/streams/run1/readme.md"),
        "---\nkind: collection\ntitle: Run 1\nlifetime: stream\nexit_when: done\n\
         entry_kinds: [decision]\nanchored_kinds: [decision]\njudged_kinds: [decision]\n\
         statuses: {proposed: open, accepted: open, superseded: terminal, dropped: terminal}\n\
         initial_status: accepted\n---\nRun 1.\n",
    )
    .unwrap();
    commit_all(&fx);

    // `adr-root` anchored on `src/boot.rs#boot`; `adr-mid` rests on `adr-root`; `law-top` implements `adr-mid`;
    // `adr-prop` is `proposed` and conflicts with `adr-root`.
    let a_root = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--kind",
            "decision",
            "--title",
            "Root boot invariant",
            "--anchor",
            "src/boot.rs#boot",
            "--text",
            "body",
            "-",
        ],
        "Boot returns 10.\n",
    );
    let root_key = serde_json::from_slice::<serde_json::Value>(&a_root.stdout).unwrap()["key"]
        .as_str()
        .unwrap()
        .to_owned();

    let a_mid = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--kind",
            "decision",
            "--rests-on",
            &root_key,
            "--title",
            "Middle boot policy",
            "--text",
            "body",
            "-",
        ],
        "Rests on root boot invariant.\n",
    );
    let mid_key = serde_json::from_slice::<serde_json::Value>(&a_mid.stdout).unwrap()["key"]
        .as_str()
        .unwrap()
        .to_owned();

    let l_top = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/laws",
            "add",
            "--kind",
            "law",
            "--implements",
            &mid_key,
            "--title",
            "Law implementing middle boot policy",
            "--text",
            "body",
            "-",
        ],
        "Implements middle boot policy.\n",
    );
    let law_key = serde_json::from_slice::<serde_json::Value>(&l_top.stdout).unwrap()["key"]
        .as_str()
        .unwrap()
        .to_owned();

    let a_prop = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--kind",
            "decision",
            "--status",
            "proposed",
            "--conflicts-with",
            &root_key,
            "--title",
            "Proposed alternative boot contract",
            "--anchor",
            "src/boot.rs#boot",
            "--text",
            "body",
            "-",
        ],
        "Alternative proposal.\n",
    );
    let prop_key = serde_json::from_slice::<serde_json::Value>(&a_prop.stdout).unwrap()["key"]
        .as_str()
        .unwrap()
        .to_owned();

    let stg = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "streams/run1",
            "add",
            "--kind",
            "decision",
            "--title",
            "Stream local decision",
            "--text",
            "body",
            "-",
        ],
        "Local to stream.\n",
    );
    assert_eq!(stg.status.code(), Some(0));
    commit_all(&fx);

    // 1. Default root `decisions --json`: includes `decision` boxes (`adr` ledger + `run1` staging), separates `proposed` from `in_force`, omits `laws` unless `--judged`!
    let dec_default = boxed(&fx, &["decisions", "--json"]);
    assert_eq!(dec_default.status.code(), Some(0));
    let dv: serde_json::Value = serde_json::from_slice(&dec_default.stdout).unwrap();
    assert_eq!(dv["schema_version"], 2, "{dv}");
    let boxes = dv["boxes"].as_array().unwrap();
    assert!(
        !boxes
            .iter()
            .any(|b| b["dir"] == "docs/boxes/knowledge/laws"),
        "default root decisions stays decision-only: {dv}"
    );
    let adr_box = boxes
        .iter()
        .find(|b| b["dir"] == "docs/boxes/knowledge/adr")
        .unwrap();
    assert_eq!(adr_box["scope"], "ledger");
    assert_eq!(adr_box["in_force"], 2);
    assert_eq!(adr_box["proposed"].as_array().unwrap().len(), 1);
    assert_eq!(adr_box["proposed"][0]["key"], prop_key);
    assert_eq!(
        adr_box["conflicts"], 0,
        "proposed conflict is not an active in_force conflict"
    );
    let stream_box = boxes
        .iter()
        .find(|b| b["dir"] == "docs/boxes/streams/run1")
        .unwrap();
    assert_eq!(stream_box["scope"], "staging");

    // 2. Mutate `src/boot.rs#boot` on disk -> 2-hop transitive `SUSPECT` reaches `law_key` in `knowledge/laws` via `decisions --judged --json`, without mutating any `.md` file!
    let law_path = root.join(format!("docs/boxes/knowledge/laws/{law_key}.md"));
    let law_bytes_before = std::fs::read(&law_path).unwrap();
    std::fs::write(
        root.join("src/boot.rs"),
        "pub fn boot() -> u32 {\n    99\n}\n",
    )
    .unwrap();

    let dec_judged = boxed(&fx, &["decisions", "--judged", "--json"]);
    assert_eq!(dec_judged.status.code(), Some(0));
    let jv: serde_json::Value = serde_json::from_slice(&dec_judged.stdout).unwrap();
    let laws_box = jv["boxes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["dir"] == "docs/boxes/knowledge/laws")
        .expect("--judged includes knowledge/laws");
    let law_entry = &laws_box["decisions"][0];
    assert_eq!(law_entry["key"], law_key);
    assert_eq!(law_entry["state"], "suspect", "{law_entry}");
    let reason_text = law_entry["reasons"][0]["text"].as_str().unwrap();
    assert!(
        reason_text.contains(&format!("implements [[{mid_key}]] -> [[{root_key}]]"))
            && reason_text.contains("src/boot.rs#boot changed"),
        "expected 2-hop provenance chain, got: {reason_text}"
    );
    assert_eq!(
        std::fs::read(&law_path).unwrap(),
        law_bytes_before,
        "SUSPECT propagation must never mutate downstream markdown files"
    );

    // 3. Hand-edit `prop_key` to `status: accepted` on disk to simulate an unmediated active conflict -> `decisions` reports `CONFLICT` + `"state": "conflict"` while preserving `"reasons"`!
    let prop_path = root.join(format!("docs/boxes/knowledge/adr/{prop_key}.md"));
    let prop_raw = std::fs::read_to_string(&prop_path).unwrap();
    std::fs::write(
        &prop_path,
        prop_raw
            .replace("status: proposed", "status: accepted")
            .replace("revisit_when: ruling on proposal\n", ""),
    )
    .unwrap();

    let dec_conflict_txt = text(&boxed(&fx, &["knowledge/adr", "decisions"]).stdout);
    assert!(dec_conflict_txt.contains("CONFLICT"), "{dec_conflict_txt}");
    let dec_conflict_json: serde_json::Value =
        serde_json::from_slice(&boxed(&fx, &["knowledge/adr", "decisions", "--json"]).stdout)
            .unwrap();
    let c_box = &dec_conflict_json["boxes"][0];
    assert_eq!(c_box["conflicts"], 2, "{c_box}");
    let root_row = c_box["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["key"] == root_key)
        .unwrap();
    assert_eq!(root_row["state"], "conflict", "{root_row}");
    assert_eq!(
        root_row["conflicts"],
        serde_json::json!([prop_key]),
        "{root_row}"
    );
    assert!(
        !root_row["reasons"].as_array().unwrap().is_empty(),
        "anchor drift suspect reasons must still be preserved when state is conflict: {root_row}"
    );

    // 4. Dropping `prop_key` (`codescout box knowledge/adr drop <prop_key>`) clears `"conflicts"`
    //    to `[]` on `root_key` and `"conflicts": 0` on `knowledge/adr` (zero stale conflict pollution)!
    let dropped = boxed(&fx, &["knowledge/adr", "drop", &prop_key]);
    assert_eq!(dropped.status.code(), Some(0), "{}", text(&dropped.stdout));
    let dec_after_drop: serde_json::Value =
        serde_json::from_slice(&boxed(&fx, &["knowledge/adr", "decisions", "--json"]).stdout)
            .unwrap();
    let after_box = &dec_after_drop["boxes"][0];
    assert_eq!(after_box["conflicts"], 0, "{after_box}");
    let root_after = after_box["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["key"] == root_key)
        .unwrap();
    assert_eq!(
        root_after["conflicts"],
        serde_json::json!([]),
        "{root_after}"
    );
    assert_eq!(root_after["state"], "suspect", "{root_after}");
}

#[test]
fn slice_3_ready_dag_and_garden_cli_contracts_respect_zero_write_and_read_only_rules() {
    // 1. Uninitialized git repo: `codescout box --json list --ready` and `codescout box --json check --garden`
    //    return exit 2 `not_shown` writing ZERO files on disk.
    let uninit = bare_repo_fixture();
    std::fs::remove_dir_all(uninit.root.join(".codescout")).unwrap();
    for args in [
        &["--json", "list", "--ready"][..],
        &["--json", "check", "--garden"][..],
    ] {
        let out = boxed(&uninit, args);
        assert_eq!(
            out.status.code(),
            Some(2),
            "{args:?}: {}",
            text(&out.stdout)
        );
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["shown"], false, "{args:?}: {v}");
        assert!(!uninit.root.join(".codescout").exists(), "{args:?}");
        assert!(!uninit.root.join("docs/boxes").exists(), "{args:?}");
    }

    // 2. Populated repo (without `runtime/runtime`): verify `list --ready`, `show` `Edges:`, and `check --garden`.
    let fx = bare_repo_fixture();
    opt_in_with(&fx, "/.codescout/derived.db*\n");
    git(&fx.root, &["config", "user.name", "t"]);
    git(&fx.root, &["config", "user.email", "t@example.com"]);
    std::fs::create_dir_all(fx.root.join("src")).unwrap();
    std::fs::write(fx.root.join("src/worker.rs"), "pub fn tick() {}\n").unwrap();
    commit_all(&fx);

    assert_eq!(
        boxed(&fx, &["new", "adr", "--title", "ADR"]).status.code(),
        Some(0)
    );
    std::fs::create_dir_all(fx.root.join("docs/boxes/work/tasks")).unwrap();
    std::fs::write(
        fx.root.join("docs/boxes/work/tasks/readme.md"),
        "---\ntitle: Tasks\nlifetime: ledger\ntype: task\n---\nTasks.\n",
    )
    .unwrap();
    commit_all(&fx);

    let add_adr = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--kind",
            "decision",
            "--title",
            "Tick scheduling contract",
            "--text",
            "body",
            "-",
        ],
        "Governed by `src/worker.rs` and `tick`.\n",
    );
    assert_eq!(add_adr.status.code(), Some(0), "{}", text(&add_adr.stdout));
    let adr_key = serde_json::from_slice::<serde_json::Value>(&add_adr.stdout).unwrap()["key"]
        .as_str()
        .unwrap()
        .to_string();

    let add_prereq = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "work/tasks",
            "add",
            "--kind",
            "task",
            "--title",
            "Prerequisite worker hook",
            "--text",
            "body",
            "-",
        ],
        &format!("Follows [[{adr_key}]] for tick scheduling.\n"),
    );
    assert_eq!(
        add_prereq.status.code(),
        Some(0),
        "{}",
        text(&add_prereq.stdout)
    );
    let prereq_key = serde_json::from_slice::<serde_json::Value>(&add_prereq.stdout).unwrap()
        ["key"]
        .as_str()
        .unwrap()
        .to_string();

    let add_child = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "work/tasks",
            "add",
            "--kind",
            "task",
            "--title",
            "Downstream consumer",
            "--rel",
            &format!("depends_on={prereq_key}"),
            "--text",
            "body",
            "-",
        ],
        "Downstream task.\n",
    );
    assert_eq!(
        add_child.status.code(),
        Some(0),
        "{}",
        text(&add_child.stdout)
    );
    let child_key = serde_json::from_slice::<serde_json::Value>(&add_child.stdout).unwrap()["key"]
        .as_str()
        .unwrap()
        .to_string();
    commit_all(&fx);

    // Keyless `codescout box list --ready --json` surfaces `prereq_key` with `unblocks == 1` and excludes `child_key` + in-force `adr_key`.
    let ready_out = boxed(&fx, &["list", "--ready", "--json"]);
    assert_eq!(
        ready_out.status.code(),
        Some(0),
        "{}",
        text(&ready_out.stdout)
    );
    let ready_json: serde_json::Value = serde_json::from_slice(&ready_out.stdout).unwrap();
    assert_eq!(ready_json["ready"], true, "{ready_json}");
    let entries = ready_json["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{ready_json}");
    assert_eq!(entries[0]["key"], prereq_key);
    assert_eq!(entries[0]["unblocks"], 1);

    // `show <child_key>` prints `Edges:` with `depends_on ->` and `dag: waiting_on`.
    let show_child = boxed(&fx, &["work/tasks", "show", &child_key]);
    assert_eq!(show_child.status.code(), Some(0));
    let show_txt = text(&show_child.stdout);
    assert!(show_txt.contains("Edges:"), "{show_txt}");
    assert!(
        show_txt.contains(&format!("depends_on -> [[{prereq_key}]] (open)")),
        "{show_txt}"
    );
    assert!(
        show_txt.contains(&format!("dag: waiting_on [[{prereq_key}]] (open)")),
        "{show_txt}"
    );

    // `codescout box check --garden --json` proposes upgrading `prereq_key -> adr_key` to `implements`
    // and anchoring `adr_key` to `src/worker.rs#tick`, exiting 0 without mutating any entry file.
    let garden_out = boxed(&fx, &["check", "--garden", "--json"]);
    assert_eq!(
        garden_out.status.code(),
        Some(0),
        "{}",
        text(&garden_out.stdout)
    );
    let gv: serde_json::Value = serde_json::from_slice(&garden_out.stdout).unwrap();
    assert_eq!(gv["shown"], true, "{gv}");
    assert_eq!(gv["propose_only"], true, "{gv}");
    assert!(
        gv["typed_edge_upgrades"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["src_key"] == prereq_key && p["dst_key"] == adr_key),
        "{gv}"
    );
    assert!(
        gv["missing_anchors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["key"] == adr_key
                && p["proposed_anchors"] == serde_json::json!(["src/worker.rs#tick"])),
        "{gv}"
    );
}

#[test]
fn slice3_readonly_kg_verbs_create_zero_files_under_codescout_and_garden_emits_executable_commands()
{
    fn snapshot_tree(dir: &std::path::Path) -> Vec<(String, u64)> {
        fn walk(base: &std::path::Path, cur: &std::path::Path, out: &mut Vec<(String, u64)>) {
            let Ok(rd) = std::fs::read_dir(cur) else {
                return;
            };
            for entry in rd.flatten() {
                let p = entry.path();
                let rel = p
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                if p.is_dir() {
                    out.push((format!("{rel}/"), 0));
                    walk(base, &p, out);
                } else {
                    let len = entry.metadata().map_or(0, |m| m.len());
                    out.push((rel, len));
                }
            }
        }
        let mut out = Vec::new();
        walk(dir, dir, &mut out);
        out.sort();
        out
    }

    fn split_cli_words(cmd: &str) -> Vec<String> {
        let mut words = Vec::new();
        let mut cur = String::new();
        let mut in_single = false;
        let mut in_double = false;
        for ch in cmd.chars() {
            match ch {
                '\'' if !in_double => in_single = !in_single,
                '"' if !in_single => in_double = !in_double,
                c if c.is_whitespace() && !in_single && !in_double => {
                    if !cur.is_empty() {
                        words.push(std::mem::take(&mut cur));
                    }
                }
                c => cur.push(c),
            }
        }
        if !cur.is_empty() {
            words.push(cur);
        }
        words
    }

    let fx = bare_repo_fixture();
    opt_in_with(&fx, "/.codescout/derived.db*\n");
    git(&fx.root, &["config", "user.name", "t"]);
    git(&fx.root, &["config", "user.email", "t@example.com"]);
    std::fs::create_dir_all(fx.root.join("src")).unwrap();
    std::fs::write(
        fx.root.join("src/worker.rs"),
        "pub fn tick() -> u32 {\n    1\n}\n\npub fn schedule() -> u32 {\n    2\n}\n",
    )
    .unwrap();
    commit_all(&fx);

    // Collections:
    // 1. `knowledge/adr` (`type: decision`, `proposed: deferred` -> needs `revisit_when`!)
    // 2. `knowledge/laws` (`entry_kinds: [law]`, `judged_kinds: [law]`, `anchored_kinds: [law]`, NO `proposed` status!)
    // 3. `work/tasks` (`type: task`, `rank: [-unblocks]`)
    assert_eq!(
        boxed(&fx, &["new", "adr", "--title", "ADR"]).status.code(),
        Some(0)
    );
    std::fs::create_dir_all(fx.root.join("docs/boxes/knowledge/laws")).unwrap();
    std::fs::write(
        fx.root.join("docs/boxes/knowledge/laws/readme.md"),
        "---\ntitle: Laws\nlifetime: ledger\nentry_kinds: [law]\njudged_kinds: [law]\nanchored_kinds: [law]\n\
         statuses: {in-force: open, dropped: terminal}\ninitial_status: in-force\n---\nLaws.\n",
    )
    .unwrap();
    std::fs::create_dir_all(fx.root.join("docs/boxes/work/tasks")).unwrap();
    std::fs::write(
        fx.root.join("docs/boxes/work/tasks/readme.md"),
        "---\ntitle: Tasks\nlifetime: ledger\ntype: task\nrank: [-unblocks]\n---\nTasks.\n",
    )
    .unwrap();
    commit_all(&fx);

    // Add 4 anchored `law` entries on `src/worker.rs#tick` (`>3` overlapping peers!) via `--distinct-from`.
    let mut law_keys: Vec<String> = Vec::new();
    for i in 1..=4 {
        let mut args: Vec<String> = vec![
            "--json".into(),
            "knowledge/laws".into(),
            "add".into(),
            "--kind".into(),
            "law".into(),
            "--title".into(),
            format!("Worker tick invariant {i}"),
            "--anchor".into(),
            "src/worker.rs#tick".into(),
        ];
        for prev in &law_keys {
            args.push("--distinct-from".into());
            args.push(prev.clone());
        }
        args.extend(["--text".into(), "body".into(), "-".into()]);
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = boxed_stdin_slice2(
            &fx,
            &arg_refs,
            &format!("Tick scheduling worker invariant {i} for router contract.\n"),
        );
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
        let k = serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()["key"]
            .as_str()
            .unwrap()
            .to_string();
        law_keys.push(k);
    }

    // Add two overlapping unanchored ADRs (`adr_a` and `adr_b`):
    // `adr_a` mentions committed `src/worker.rs#tick` AND an untracked `src/untracked.rs#draft`!
    std::fs::write(
        fx.root.join("src/untracked.rs"),
        "pub fn draft() -> bool {\n    false\n}\n",
    )
    .unwrap();

    let add_adr_a = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--kind",
            "decision",
            "--title",
            "Tick scheduling worker dispatch contract",
            "--text",
            "body",
            "-",
        ],
        "Tick scheduling worker dispatch contract in `src/worker.rs#tick` (and draft `src/untracked.rs#draft`).\n",
    );
    assert_eq!(
        add_adr_a.status.code(),
        Some(0),
        "{}",
        text(&add_adr_a.stdout)
    );
    let adr_a = serde_json::from_slice::<serde_json::Value>(&add_adr_a.stdout).unwrap()["key"]
        .as_str()
        .unwrap()
        .to_string();

    let add_adr_b = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--kind",
            "decision",
            "--title",
            "Tick scheduling worker dispatch rules",
            "--anchor",
            "src/worker.rs#schedule",
            "--text",
            "body",
            "-",
        ],
        "Tick scheduling worker dispatch contract rules for tick scheduling.\n",
    );
    assert_eq!(
        add_adr_b.status.code(),
        Some(0),
        "{}",
        text(&add_adr_b.stdout)
    );
    let adr_b = serde_json::from_slice::<serde_json::Value>(&add_adr_b.stdout).unwrap()["key"]
        .as_str()
        .unwrap()
        .to_string();

    // Add task prose-citing `adr_a` + downstream dependent task.
    let add_task1 = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "work/tasks",
            "add",
            "--kind",
            "task",
            "--title",
            "Implement tick worker",
            "--text",
            "body",
            "-",
        ],
        &format!("Implements [[{adr_a}]] in worker.\n"),
    );
    assert_eq!(
        add_task1.status.code(),
        Some(0),
        "{}",
        text(&add_task1.stdout)
    );
    let task1 = serde_json::from_slice::<serde_json::Value>(&add_task1.stdout).unwrap()["key"]
        .as_str()
        .unwrap()
        .to_string();

    let add_task2 = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "work/tasks",
            "add",
            "--kind",
            "task",
            "--title",
            "Verify tick worker",
            "--rel",
            &format!("depends_on={task1}"),
            "--text",
            "body",
            "-",
        ],
        "Downstream verification.\n",
    );
    assert_eq!(
        add_task2.status.code(),
        Some(0),
        "{}",
        text(&add_task2.stdout)
    );
    let task2 = serde_json::from_slice::<serde_json::Value>(&add_task2.stdout).unwrap()["key"]
        .as_str()
        .unwrap()
        .to_string();

    // Commit tracked docs/boxes (keeping `src/untracked.rs` untracked!).
    git(&fx.root, &["add", "docs"]);
    git(&fx.root, &["commit", "-q", "-m", "boxes"]);

    // PART A (Finding 2.3): Remove any `derived.db*` / `.build-lock` under `.codescout/`, snapshot
    // `.codescout/`, run all read-only KG verbs (`check --garden`, `list --ready`, `find`, `show`,
    // `graph`, and `hot-view`), and assert ZERO files were created or modified under `.codescout/`!
    for name in [
        "derived.db",
        "derived.db-wal",
        "derived.db-shm",
        "derived.db.vectors",
        "derived.db.vectors-wal",
        "derived.db.vectors-shm",
        ".build-lock",
    ] {
        let _ = std::fs::remove_file(fx.root.join(".codescout").join(name));
    }
    let cs_dir = fx.root.join(".codescout");
    assert!(cs_dir.is_dir(), "repo is opted-in with .codescout/");
    let before_cs = snapshot_tree(&cs_dir);

    let garden_out = boxed(&fx, &["check", "--garden", "--all", "--json"]);
    assert_eq!(
        garden_out.status.code(),
        Some(0),
        "{}",
        text(&garden_out.stdout)
    );
    assert_eq!(
        boxed(&fx, &["list", "--ready", "--json"]).status.code(),
        Some(0)
    );
    assert_eq!(
        boxed(&fx, &["find", "Tick scheduling", "--json"])
            .status
            .code(),
        Some(0)
    );
    assert_eq!(
        boxed(&fx, &["work/tasks", "show", &task2, "--json"])
            .status
            .code(),
        Some(0)
    );
    assert_eq!(
        boxed(&fx, &["knowledge/adr", "show", &adr_b, "--json"])
            .status
            .code(),
        Some(0)
    );
    assert_eq!(boxed(&fx, &["decisions", "--json"]).status.code(), Some(0));
    assert_eq!(boxed(&fx, &["graph", "--json"]).status.code(), Some(0));
    let hv_out = std::process::Command::new(env!("CARGO_BIN_EXE_codescout"))
        .current_dir(&fx.root)
        .args(["hot-view", "work/tasks", "--json"])
        .output()
        .unwrap();
    assert_eq!(hv_out.status.code(), Some(0), "{}", text(&hv_out.stdout));
    let hv_json: serde_json::Value = serde_json::from_slice(&hv_out.stdout).unwrap();
    assert_eq!(hv_json["entries"][0]["row"]["key"], task1, "{hv_json}");
    assert_eq!(
        hv_json["entries"][0]["rank"],
        serde_json::json!(["unblocks:1"]),
        "{hv_json}"
    );

    let after_cs = snapshot_tree(&cs_dir);
    assert_eq!(
        before_cs, after_cs,
        "read-only KG verbs must create or modify ZERO files under .codescout/"
    );

    // PART B (Finding 1.5): Parse and EXECUTE the verbatim CLI commands emitted by `check --garden`
    // across `typed_edge_upgrades`, `missing_anchors` (with 4 > 3 overlapping peers and skipping
    // untracked `src/untracked.rs`), and `latent_conflicts` (both `proposed: deferred` ADR and
    // non-`proposed` `knowledge/laws`), asserting exit code 0 on every command!
    let gv: serde_json::Value = serde_json::from_slice(&garden_out.stdout).unwrap();

    // 1. Execute `typed_edge_upgrades` command (`task1 -> adr_a`).
    let upgrade_cmd = gv["typed_edge_upgrades"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["src_key"] == task1 && p["dst_key"] == adr_a)
        .expect("upgrade proposal")["command"]
        .as_str()
        .unwrap();
    let up_words = split_cli_words(upgrade_cmd);
    assert_eq!(&up_words[..2], ["codescout", "box"]);
    let up_args: Vec<&str> = up_words[2..].iter().map(String::as_str).collect();
    let up_exec = boxed(&fx, &up_args);
    assert_eq!(
        up_exec.status.code(),
        Some(0),
        "executing `{upgrade_cmd}` failed:\nstdout={}\nstderr={}",
        text(&up_exec.stdout),
        text(&up_exec.stderr)
    );

    // 2. Execute `missing_anchors` command on `adr_a` (must include all 4 `--distinct-from` law peers
    //    and omit untracked `src/untracked.rs`!).
    let anchor_prop = gv["missing_anchors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["key"] == adr_a)
        .expect("missing_anchors proposal for adr_a");
    let anchor_cmd = anchor_prop["command"].as_str().unwrap();
    assert!(
        !anchor_cmd.contains("untracked.rs"),
        "untracked file must never be proposed: {anchor_cmd}"
    );
    assert_eq!(
        anchor_cmd.matches("--distinct-from").count(),
        4,
        "all 4 overlapping law peers must get --distinct-from (no .take(3) truncation): {anchor_cmd}"
    );
    let anc_words = split_cli_words(anchor_cmd);
    let anc_args: Vec<&str> = anc_words[2..].iter().map(String::as_str).collect();
    let anc_exec = boxed(&fx, &anc_args);
    assert_eq!(
        anc_exec.status.code(),
        Some(0),
        "executing `{anchor_cmd}` failed:\nstdout={}\nstderr={}",
        text(&anc_exec.stdout),
        text(&anc_exec.stderr)
    );

    // 3. Re-run `check --garden --all --json` and execute `latent_conflicts`:
    //    - ADR vs ADR (`proposed: deferred` -> `conflict_command` includes `revisit_when` JSON and exits 0!)
    //    - ADR vs Law or Law vs Law (test BOTH `distinct_command` AND non-`proposed` `law` `conflict_command`!)
    let gv2: serde_json::Value =
        serde_json::from_slice(&boxed(&fx, &["check", "--garden", "--all", "--json"]).stdout)
            .unwrap();
    let conflicts = gv2["latent_conflicts"].as_array().unwrap();

    // 3a. Execute `conflict_command` on the `(adr_a, adr_b)` pair (`proposed: deferred`).
    let adr_pair = conflicts
        .iter()
        .find(|c| {
            (c["key_a"] == adr_a && c["key_b"] == adr_b)
                || (c["key_a"] == adr_b && c["key_b"] == adr_a)
        })
        .expect("latent conflict between adr_a and adr_b");
    let adr_conflict_cmd = adr_pair["conflict_command"].as_str().unwrap();
    assert!(
        adr_conflict_cmd.contains("revisit_when"),
        "`proposed: deferred` ADR conflict command must include revisit_when: {adr_conflict_cmd}"
    );
    let ac_words = split_cli_words(adr_conflict_cmd);
    let ac_args: Vec<&str> = ac_words[2..].iter().map(String::as_str).collect();
    let ac_exec = boxed(&fx, &ac_args);
    assert_eq!(
        ac_exec.status.code(),
        Some(0),
        "executing ADR conflict_command `{adr_conflict_cmd}` failed:\nstdout={}\nstderr={}",
        text(&ac_exec.stdout),
        text(&ac_exec.stderr)
    );

    // 3b. Add two unlinked lexical-twin `knowledge/laws` entries (no `proposed` status!) so
    //     `latent_conflicts` emits a non-`proposed` law-pair `distinct_command` and `conflict_command`,
    //     then execute both verbatim and assert exit 0!
    let law_u1 = serde_json::from_slice::<serde_json::Value>(
        &boxed_stdin_slice2(
            &fx,
            &[
                "--json",
                "knowledge/laws",
                "add",
                "--kind",
                "law",
                "--title",
                "Quorum lease fencing epoch protocol",
                "--text",
                "body",
                "-",
            ],
            "Quorum lease fencing epoch validation consensus protocol.\n",
        )
        .stdout,
    )
    .unwrap()["key"]
        .as_str()
        .unwrap()
        .to_string();
    let law_u2 = serde_json::from_slice::<serde_json::Value>(
        &boxed_stdin_slice2(
            &fx,
            &[
                "--json",
                "knowledge/laws",
                "add",
                "--kind",
                "law",
                "--title",
                "Quorum lease fencing epoch validation",
                "--text",
                "body",
                "-",
            ],
            "Quorum lease fencing epoch validation consensus protocol.\n",
        )
        .stdout,
    )
    .unwrap()["key"]
        .as_str()
        .unwrap()
        .to_string();
    let law_u3 = serde_json::from_slice::<serde_json::Value>(
        &boxed_stdin_slice2(
            &fx,
            &[
                "--json",
                "knowledge/laws",
                "add",
                "--kind",
                "law",
                "--title",
                "Quorum lease fencing epoch consensus",
                "--text",
                "body",
                "-",
            ],
            "Quorum lease fencing epoch validation consensus protocol.\n",
        )
        .stdout,
    )
    .unwrap()["key"]
        .as_str()
        .unwrap()
        .to_string();

    let gv3: serde_json::Value =
        serde_json::from_slice(&boxed(&fx, &["check", "--garden", "--all", "--json"]).stdout)
            .unwrap();
    let law_conflicts = gv3["latent_conflicts"].as_array().unwrap();
    let pair_12 = law_conflicts
        .iter()
        .find(|c| {
            (c["key_a"] == law_u1 && c["key_b"] == law_u2)
                || (c["key_a"] == law_u2 && c["key_b"] == law_u1)
        })
        .expect("latent conflict between law_u1 and law_u2");
    let dist_cmd = pair_12["distinct_command"].as_str().unwrap();
    let dist_words = split_cli_words(dist_cmd);
    let dist_args: Vec<&str> = dist_words[2..].iter().map(String::as_str).collect();
    let dist_exec = boxed(&fx, &dist_args);
    assert_eq!(
        dist_exec.status.code(),
        Some(0),
        "executing law distinct_command `{dist_cmd}` failed:\nstdout={}\nstderr={}",
        text(&dist_exec.stdout),
        text(&dist_exec.stderr)
    );

    let pair_23 = law_conflicts
        .iter()
        .find(|c| {
            (c["key_a"] == law_u2 && c["key_b"] == law_u3)
                || (c["key_a"] == law_u3 && c["key_b"] == law_u2)
        })
        .expect("latent conflict between law_u2 and law_u3");
    let law_conf_cmd = pair_23["conflict_command"].as_str().unwrap();
    assert!(
        !law_conf_cmd.contains("--conflicts-with"),
        "non-`proposed` law box must never emit active-conflict `edit --conflicts-with`: {law_conf_cmd}"
    );
    let lc_words = split_cli_words(law_conf_cmd);
    let lc_args: Vec<&str> = lc_words[2..].iter().map(String::as_str).collect();
    let lc_exec = boxed(&fx, &lc_args);
    assert_eq!(
        lc_exec.status.code(),
        Some(0),
        "executing law conflict_command `{law_conf_cmd}` failed:\nstdout={}\nstderr={}",
        text(&lc_exec.stdout),
        text(&lc_exec.stderr)
    );
}

#[test]
fn box_check_open_and_root_agree_when_a_duplicate_cited_file_is_deleted_from_disk() {
    let fx = repo_fixture();
    put(&fx, "docs/boxes/l/l/readme.md", DECISION_BOX);
    put(&fx, "docs/boxes/m/m/readme.md", DECISION_BOX);
    put(&fx, "docs/boxes/n/n/readme.md", DECISION_BOX);
    put(&fx, "docs/boxes/p/p/readme.md", DECISION_BOX);
    put(
        &fx,
        "docs/boxes/l/l/2026-11-01-a.md",
        &decision_file(
            "A",
            "done",
            "2026-11-01",
            "closed: 2026-11-01\n",
            "**Rests on:** [[2026-11-02-twin]]",
        ),
    );
    let twin = decision_file("Twin", "open", "2026-11-02", "", "");
    put(&fx, "docs/boxes/m/m/2026-11-02-twin.md", &twin);
    put(&fx, "docs/boxes/n/n/2026-11-02-twin.md", &twin);
    commit_all(&fx);

    // 1. One of two tracked files deleted from disk (unstaged `rm`): only `n/n/2026-11-02-twin.md`
    //    survives, so `box l check`, `box l`, `box l show`, and the root view must all agree and
    //    must NOT emit "names 2 documents".
    std::fs::remove_file(fx.root.join("docs/boxes/m/m/2026-11-02-twin.md")).unwrap();

    let check_out = boxed(&fx, &["l", "check"]);
    let check_text = text(&check_out.stdout);
    assert_eq!(
        check_out.status.code(),
        Some(0),
        "{check_text}{}",
        text(&check_out.stderr)
    );
    assert!(check_text.contains("no findings."), "{check_text}");
    assert!(!check_text.contains("names 2 documents"), "{check_text}");

    let open_out = boxed(&fx, &["l", "--json"]);
    assert_eq!(
        open_out.status.code(),
        Some(0),
        "{}",
        text(&open_out.stderr)
    );
    let open_json: serde_json::Value = serde_json::from_slice(&open_out.stdout).unwrap();
    assert_eq!(open_json["decisions"]["suspect"], 0, "{open_json}");

    let root_out = boxed(&fx, &["--json"]);
    assert_eq!(
        root_out.status.code(),
        Some(0),
        "{}",
        text(&root_out.stderr)
    );
    let root_json: serde_json::Value = serde_json::from_slice(&root_out.stdout).unwrap();
    let l_col = root_json["collections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["key"] == "l")
        .expect("collection l in root view");
    assert_eq!(l_col["hot"], 0, "{root_json}");

    let show_out = boxed(&fx, &["l", "show", "2026-11-01-a", "--json"]);
    assert_eq!(
        show_out.status.code(),
        Some(0),
        "{}",
        text(&show_out.stderr)
    );
    let show_json: serde_json::Value = serde_json::from_slice(&show_out.stdout).unwrap();
    assert_eq!(
        show_json["edges"]["suspect"],
        serde_json::json!([]),
        "{show_json}"
    );

    // 2. Both tracked files deleted from disk: must report "names no document", not "names 2
    //    documents", and agree with the root view.
    std::fs::remove_file(fx.root.join("docs/boxes/n/n/2026-11-02-twin.md")).unwrap();

    let check_both_gone = boxed(&fx, &["l", "check", "--json"]);
    let both_gone_json: serde_json::Value =
        serde_json::from_slice(&check_both_gone.stdout).unwrap();
    let suspect = both_gone_json["suspect"].as_array().unwrap();
    assert_eq!(suspect.len(), 1, "{both_gone_json}");
    assert!(
        suspect[0]
            .as_str()
            .unwrap()
            .contains("rests on [[2026-11-02-twin]], which names no document"),
        "{both_gone_json}"
    );
    let root_both_gone: serde_json::Value =
        serde_json::from_slice(&boxed(&fx, &["--json"]).stdout).unwrap();
    let l_col = root_both_gone["collections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["key"] == "l")
        .expect("collection l");
    assert_eq!(l_col["hot"], 1, "{root_both_gone}");

    // 3. Unstaged move into box p (m and n tracked-and-gone, p untracked-and-present): resolves
    //    to the one file on disk, so check is clean again.
    put(&fx, "docs/boxes/p/p/2026-11-02-twin.md", &twin);
    let check_moved = boxed(&fx, &["l", "check"]);
    assert_eq!(
        check_moved.status.code(),
        Some(0),
        "{}{}",
        text(&check_moved.stdout),
        text(&check_moved.stderr)
    );

    // 4. Three tracked files, one removed from disk (2 remain): reports "names 2 documents", not
    //    "names 3 documents".
    put(&fx, "docs/boxes/m/m/2026-11-02-twin.md", &twin);
    put(&fx, "docs/boxes/n/n/2026-11-02-twin.md", &twin);
    commit_all(&fx);
    std::fs::remove_file(fx.root.join("docs/boxes/m/m/2026-11-02-twin.md")).unwrap();

    let check_trio: serde_json::Value =
        serde_json::from_slice(&boxed(&fx, &["l", "check", "--json"]).stdout).unwrap();
    let suspect = check_trio["suspect"].as_array().unwrap();
    assert_eq!(suspect.len(), 1, "{check_trio}");
    assert!(
        suspect[0]
            .as_str()
            .unwrap()
            .contains("rests on [[2026-11-02-twin]], which names 2 documents"),
        "{check_trio}"
    );
}

/// The ledger `l` with `open` and `working` live, its entries `titles`, each with the body
/// `Alpha beta.`.
fn flow_box(titles: &[&str]) -> Fixture {
    let fx = fixture();
    opt_in(&fx);
    box_with_verb_in(
        &fx,
        "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, working: open, fixed: terminal}\ninitial_status: open\n---\nReadme.\n",
        "none",
        "",
    );
    for title in titles {
        let out = boxed_stdin(
            &fx,
            &[
                "l", "add", "--kind", "f", "--title", title, "--text", "body", "-",
            ],
            "Alpha beta.\n",
        );
        assert!(out.status.success(), "{}", text(&out.stdout));
    }
    fx
}

/// The files of the entries of the ledger `l`, joined.
fn flow_entries(fx: &Fixture) -> String {
    entry_files(fx, "l/l")
        .iter()
        .map(|rel| std::fs::read_to_string(fx.root.join(rel)).unwrap())
        .collect()
}

const NOT_READ: &str = "stdin was not read";

// The four calls in which a flag stood next to JSON on stdin. With `-` both are written; without it
// the flags are, and a note says that stdin was not read.
// mutation: `-` is ignored next to a flag, stdin is read without it, or no note says that it was not.
#[test]
fn box_edit_merges_the_json_on_stdin_with_a_flag_only_when_a_dash_asks() {
    for (flags, stdin, by_flags, by_stdin) in [
        (
            &["--tag", "slow"][..],
            "{\"title\": \"Third\", \"body\": \"whole\\n\"}",
            "slow",
            &["title: Third", "whole"][..],
        ),
        (
            &["--title", "Second"],
            "{\"body\": \"whole\\n\"}",
            "title: Second",
            &["whole"],
        ),
        (
            &["--status", "working"],
            "{\"old\": \"Alpha\", \"new\": \"Gamma\"}",
            "status: working",
            &["Gamma beta"],
        ),
        (
            &["--old", "Alpha", "--new", "Gamma"],
            "{\"title\": \"Third\"}",
            "Gamma beta",
            &["title: Third"],
        ),
    ] {
        for dash in [true, false] {
            let fx = flow_box(&["First"]);
            let mut args = vec!["l", "edit", "First"];
            args.extend_from_slice(flags);
            if dash {
                args.push("-");
            }
            let out = boxed_stdin(&fx, &args, stdin);
            let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
            assert_eq!(out.status.code(), Some(0), "{args:?}: {said}");
            let file = flow_entries(&fx);
            assert!(file.contains(by_flags), "{args:?}: {file}");
            for part in by_stdin {
                assert_eq!(file.contains(part), dash, "{args:?} {part}: {file}");
            }
            assert_eq!(said.matches("git add -- ").count(), 1, "{args:?}: {said}");
            assert_eq!(
                said.matches(NOT_READ).count(),
                usize::from(!dash),
                "{args:?}: {said}"
            );
        }
    }
}

// A `-` whose stdin cannot be merged writes nothing.
#[test]
fn box_edit_with_a_dash_refuses_a_key_given_twice_and_an_empty_stdin() {
    let fx = flow_box(&["First"]);
    let before = flow_entries(&fx);
    for stdin in ["{\"title\": \"Other\"}", ""] {
        let out = boxed_stdin(
            &fx,
            &["l", "edit", "First", "--title", "Second", "-"],
            stdin,
        );
        assert_eq!(
            out.status.code(),
            Some(2),
            "{stdin:?}: {}",
            text(&out.stdout)
        );
        assert_eq!(flow_entries(&fx), before, "{stdin:?}");
    }
}

// A loop that reads its rows from a file runs `edit` with stdin on that file.
// mutation: `edit` reads stdin when its flags give the change, and the loop loses rows.
#[cfg(unix)]
#[test]
fn box_edit_leaves_the_rows_of_the_loop_that_runs_it() {
    let fx = flow_box(&["Row one", "Row two", "Row three"]);
    let rows = fx.state.path().join("rows");
    std::fs::write(&rows, "Row one\nRow two\nRow three\n").unwrap();
    let mut sh = Command::new("sh");
    sh.arg("-c")
        .arg("while read -r row; do echo \"row $row\"; \"$0\" box l edit \"$row\" --status working || exit 1; done < \"$1\"")
        .arg(env!("CARGO_BIN_EXE_codescout"))
        .arg(&rows)
        .current_dir(&fx.root);
    for (name, value) in box_command(&fx, &fx.root, None, &[]).get_envs() {
        match value {
            Some(value) => sh.env(name, value),
            None => sh.env_remove(name),
        };
    }
    let out = sh.output().unwrap();
    let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert!(out.status.success(), "{said}");
    assert_eq!(said.matches("row Row ").count(), 3, "{said}");
    assert_eq!(
        flow_entries(&fx).matches("status: working").count(),
        3,
        "{said}"
    );
    // Rows wait after the first and the second call, and none after the third.
    assert_eq!(said.matches(NOT_READ).count(), 2, "{said}");
}

// What stdin is decides the note: only bytes that wait on it, and a stdin that stays open and idle
// neither blocks nor fails the call.
#[cfg(unix)]
#[test]
fn box_edit_notes_only_a_stdin_that_holds_unread_bytes() {
    use std::io::{Seek, SeekFrom};
    use std::process::Stdio;
    let fx = flow_box(&["First"]);
    let edit = |tag: &str, stdin: Stdio| {
        let mut cmd = box_command(&fx, &fx.root, None, &["l", "edit", "First", "--tag", tag]);
        cmd.stdin(stdin)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd.spawn().unwrap()
    };
    let said = |child: std::process::Child| {
        let out = child.wait_with_output().unwrap();
        let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
        assert_eq!(out.status.code(), Some(0), "{said}");
        said
    };

    // The pipe stays open and nothing is written to it until the call has ended.
    let mut idle = edit("idle", Stdio::piped());
    let held = idle.stdin.take().unwrap();
    let started = std::time::Instant::now();
    while idle.try_wait().unwrap().is_none() {
        assert!(
            started.elapsed().as_secs() < 15,
            "an idle stdin blocks the call"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    drop(held);
    assert!(!said(idle).contains(NOT_READ));

    assert!(!said(edit("null", Stdio::null())).contains(NOT_READ));

    let out = boxed_stdin(&fx, &["l", "edit", "First", "--tag", "closed"], "");
    assert!(
        !text(&out.stdout).contains(NOT_READ),
        "{}",
        text(&out.stdout)
    );

    let path = fx.state.path().join("held");
    std::fs::write(&path, "{}\n").unwrap();
    let mut file = std::fs::File::open(&path).unwrap();
    file.seek(SeekFrom::End(0)).unwrap();
    assert!(!said(edit("end", Stdio::from(file))).contains(NOT_READ));

    let file = std::fs::File::open(&path).unwrap();
    assert!(said(edit("unread", Stdio::from(file))).contains(NOT_READ));
}

// The other verbs that take a text: `now`, `close`, `scratch edit` and `scratch close`.

const REASON_ON_STDIN: &str = "read `-` as the reason on stdin";

/// The output of `out` as one text.
fn said_by(out: &Output) -> String {
    format!("{}{}", text(&out.stdout), text(&out.stderr))
}

const SCRATCH_SESSION: &str = "stdin-verbs";

/// `codescout box <args>` of the session [`SCRATCH_SESSION`], whose scratch box lives under the
/// fixture's state folder, ready to spawn.
fn session_command(fx: &Fixture, args: &[&str]) -> Command {
    let resident = fx.state.path().join("resident");
    box_command_with(
        fx,
        &fx.root,
        Some(SCRATCH_SESSION),
        args,
        &[("CODESCOUT_RESIDENT_ROOT", &resident)],
    )
}

/// [`session_command`] with `input` on stdin.
fn session_stdin(fx: &Fixture, args: &[&str], input: &str) -> Output {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = session_command(fx, args)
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
    child.wait_with_output().unwrap()
}

/// A new entry of the scratch box of [`SCRATCH_SESSION`], and its key.
fn scratch_entry(fx: &Fixture, title: &str) -> String {
    let out = session_stdin(
        fx,
        &[
            "scratch", "add", "--title", title, "--json", "--text", "body", "-",
        ],
        "Alpha beta.\n",
    );
    assert_eq!(out.status.code(), Some(0), "{}", said_by(&out));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    v["key"].as_str().unwrap().to_string()
}

/// The whole text of the entry `key`, as `scratch show --full` prints it.
fn scratch_text(fx: &Fixture, key: &str) -> String {
    let out = session_stdin(fx, &["scratch", "show", key, "--full"], "");
    assert_eq!(out.status.code(), Some(0), "{}", said_by(&out));
    text(&out.stdout)
}

// A lone `-` after the status of `close` is stdin, and an empty one is refused.
// mutation: `-` is written as the reason, or an empty stdin closes the entry.
#[test]
fn box_close_reads_the_reason_from_stdin_after_a_lone_dash() {
    let fx = flow_box(&["First"]);
    let before = flow_entries(&fx);
    for empty in ["", "  \n"] {
        let out = boxed_stdin(&fx, &["l", "close", "First", "fixed", "-"], empty);
        assert_eq!(out.status.code(), Some(2), "{empty:?}: {}", said_by(&out));
        assert!(!said_by(&out).contains(NOT_READ), "{}", said_by(&out));
        assert_eq!(flow_entries(&fx), before, "{empty:?}");
    }
    let out = boxed_stdin(
        &fx,
        &["l", "close", "First", "fixed", "-"],
        "WHY it closed\n",
    );
    let said = said_by(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(said.contains(REASON_ON_STDIN), "{said}");
    assert!(!said.contains(NOT_READ), "{said}");
    let file = flow_entries(&fx);
    assert!(file.contains("## Closed\n\nWHY it closed\n"), "{file}");
}

// Words and a trailing `-` give the text twice; a `-` elsewhere is part of the text.
// mutation: the trailing `-` is written as text, or a `-` in the middle is refused.
#[test]
fn box_now_and_close_refuse_words_with_a_trailing_dash() {
    let fx = flow_box(&["First", "Second"]);
    let before = flow_entries(&fx);
    for (args, forms) in [
        (
            &["l", "now", "First", "some", "words", "-"][..],
            ["`now <entry> <words>`", "`now <entry> -`"],
        ),
        (
            &["l", "close", "First", "fixed", "some", "words", "-"],
            [
                "`close <entry> <status> <words>`",
                "`close <entry> <status> -`",
            ],
        ),
    ] {
        let out = boxed_stdin(&fx, args, "STDINTEXT\n");
        let said = said_by(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {said}");
        for form in forms {
            assert!(said.contains(form), "{args:?} {form}: {said}");
        }
        assert!(!said.contains(NOT_READ), "{args:?}: {said}");
        assert_eq!(flow_entries(&fx), before, "{args:?}");
    }
    for (args, written) in [
        (
            &["l", "now", "First", "fix", "a", "-", "b"][..],
            "fix a - b",
        ),
        (&["l", "now", "First", "ends in a -"], "ends in a -"),
        (
            &["l", "close", "Second", "fixed", "-", "c", "d"],
            "## Closed\n\n- c d",
        ),
    ] {
        let out = boxed_stdin(&fx, args, "");
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", said_by(&out));
        let file = flow_entries(&fx);
        assert!(file.contains(written), "{args:?}: {file}");
    }
}

// The words after the status of `scratch close` are its reason, and a lone `-` there is stdin.
// mutation: the words are dropped, `-` is not read, or a text given twice is written.
#[test]
fn box_scratch_close_takes_the_words_or_a_dash_as_the_reason() {
    let fx = flow_box(&[]);
    let words = scratch_entry(&fx, "Words");
    let dash = scratch_entry(&fx, "Dash");
    let kept = scratch_entry(&fx, "Kept");

    for (args, stdin) in [
        (
            &["scratch", "close", &kept, "done", "some", "words", "-"][..],
            "STDINREASON",
        ),
        (
            &[
                "scratch", "close", &kept, "done", "words", "--text", "reason", "-",
            ],
            "STDINREASON",
        ),
        (&["scratch", "close", &kept, "done", "-"], ""),
        (&["scratch", "close", &kept, "done", "-"], " \n"),
        (&["scratch", "close", &kept, "done", ""], ""),
        (&["scratch", "close", &kept, "done", "--reason", "x"], ""),
    ] {
        let out = session_stdin(&fx, args, stdin);
        let said = said_by(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?} {stdin:?}: {said}");
        assert!(!said.contains(NOT_READ), "{args:?}: {said}");
        let entry = scratch_text(&fx, &kept);
        assert!(!entry.contains("## Closed"), "{args:?}: {entry}");
        assert!(entry.contains("[open"), "{args:?}: {entry}");
    }

    let out = session_stdin(
        &fx,
        &["scratch", "close", &words, "done", "WORDREASON", "here"],
        "",
    );
    let said = said_by(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(
        said.contains("read the words after the status as the reason"),
        "{said}"
    );
    let entry = scratch_text(&fx, &words);
    assert!(entry.contains("## Closed\n\nWORDREASON here"), "{entry}");

    let out = session_stdin(
        &fx,
        &["scratch", "close", &dash, "dropped", "-"],
        "STDINREASON\n",
    );
    let said = said_by(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(said.contains(REASON_ON_STDIN), "{said}");
    assert!(!said.contains(NOT_READ), "{said}");
    let entry = scratch_text(&fx, &dash);
    assert!(entry.contains("## Closed\n\nSTDINREASON"), "{entry}");
}

// mutation: a stray `-` of `scratch edit` is ignored, and the rest of the call is written.
#[test]
fn box_scratch_edit_refuses_a_stray_dash() {
    let fx = flow_box(&[]);
    let key = scratch_entry(&fx, "First");
    let before = scratch_text(&fx, &key);
    for args in [
        &["scratch", "edit", &key, "--title", "Second", "-"][..],
        &["scratch", "edit", &key, "-"],
        &["scratch", "edit", "-", &key, "--title", "Second"],
    ] {
        let out = session_stdin(&fx, args, "{\"old\": \"Alpha\", \"new\": \"Gamma\"}");
        let said = said_by(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {said}");
        assert!(said.contains("`--text body -`"), "{args:?}: {said}");
        assert!(!said.contains(NOT_READ), "{args:?}: {said}");
        assert_eq!(scratch_text(&fx, &key), before, "{args:?}");
    }
}

/// The calls of `now`, `close`, `scratch edit` and `scratch close` that do not read stdin, each
/// with the words of its note that name the form that works.
fn calls_that_leave_stdin(scratch: &[String; 3]) -> Vec<(Vec<&str>, &'static str)> {
    let [a, b, c] = scratch;
    vec![
        (
            vec!["l", "now", "First", "some", "words"],
            "`now <entry> -`",
        ),
        (
            vec!["l", "now", "First", "{\"text\": \"by argument\"}"],
            "`now <entry> -`",
        ),
        (vec!["l", "close", "First", "fixed"], "`now <entry> -`"),
        (
            vec!["l", "close", "Second", "fixed", "because"],
            "`now <entry> -`",
        ),
        (
            vec!["scratch", "edit", a, "--title", "Retitled"],
            "`--text body -`",
        ),
        (
            vec!["scratch", "close", b, "done"],
            "`close <entry> done|dropped -`",
        ),
        (
            vec!["scratch", "close", c, "done", "because"],
            "`close <entry> done|dropped -`",
        ),
    ]
}

// A call that succeeds and leaves bytes on stdin says so once, and writes none of them.
// mutation: no note, a second note, or the bytes are read without `-`.
#[test]
fn box_verbs_note_the_bytes_they_leave_on_stdin() {
    for json in [false, true] {
        let fx = flow_box(&["First", "Second"]);
        let scratch = ["A", "B", "C"].map(|t| scratch_entry(&fx, t));
        for (mut args, form) in calls_that_leave_stdin(&scratch) {
            if json {
                args.push("--json");
            }
            let out = session_stdin(&fx, &args, "STDINTEXT\n");
            let said = said_by(&out);
            assert_eq!(out.status.code(), Some(0), "{args:?}: {said}");
            assert_eq!(said.matches(NOT_READ).count(), 1, "{args:?}: {said}");
            assert!(
                said.contains("a loop or a script feeds it"),
                "{args:?}: {said}"
            );
            assert!(said.contains(form), "{args:?} {form}: {said}");
            if json {
                let v: serde_json::Value = serde_json::from_slice(&out.stdout)
                    .unwrap_or_else(|e| panic!("{args:?}: {e}: {said}"));
                let notes = v["notes"].as_array().unwrap();
                assert!(
                    notes.iter().any(|n| n.as_str().unwrap().contains(NOT_READ)),
                    "{args:?}: {said}"
                );
            }
        }
        let mut written = flow_entries(&fx);
        for key in &scratch {
            written.push_str(&scratch_text(&fx, key));
        }
        assert!(!written.contains("STDINTEXT"), "{written}");
    }
}

/// The ledger `l`, whose entries `First` to `Third` can be promoted, superseded and reaffirmed, and
/// the ledger `m` beside it, a target of `promote`; and the keys of the three.
fn filing_boxes() -> (Fixture, [String; 3]) {
    let fx = fixture();
    opt_in(&fx);
    for key in ["l", "m"] {
        put(
            &fx,
            &format!("docs/boxes/{key}/{key}/readme.md"),
            "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, promoted: terminal, superseded: terminal}\ninitial_status: open\nanchored_kinds: [f]\n---\nReadme.\n\n## Entry template\n\nTemplate text.\n",
        );
    }
    put(&fx, "NOTES.md", "Notes.\n");
    let keys = ["First", "Second", "Third"].map(|title| {
        let add = [
            "l", "add", "--kind", "f", "--title", title, "--json", "--text", "body", "-",
        ];
        let out = boxed_stdin(&fx, &add, "Alpha beta.\n");
        assert_eq!(out.status.code(), Some(0), "{}", said_by(&out));
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        v["key"].as_str().unwrap().to_string()
    });
    commit_all(&fx);
    (fx, keys)
}

// `add`, `promote`, `supersede`, `reaffirm` and `scratch add` take a text too: a call that leaves it
// on stdin says so once and names a call that writes it, and that call works.
// mutation: no note for one of the verbs, the bytes are read without `-`, or the note names a call
// that is refused.
#[test]
fn box_verbs_that_file_an_entry_note_the_bytes_they_leave_on_stdin() {
    for json in [false, true] {
        let (fx, [first, second, third]) = filing_boxes();
        for (args, form, repair) in [
            (
                &["l", "add", "--kind", "f", "--title", "Fresh"][..],
                "`now <new entry> -`",
                &["l", "now", "Fresh", "-"][..],
            ),
            (
                &["l", "promote", &first, "--to", "m", "--title", "Moved"],
                "`now <new entry> -`",
                &["m", "now", "Moved", "-"],
            ),
            (
                &["l", "supersede", &second, "--title", "Newer"],
                "`now <new entry> -`",
                &["l", "now", "Newer", "-"],
            ),
            (
                &["l", "reaffirm", &third],
                "`reaffirm <entry> --text reason -`",
                &["l", "reaffirm", &third, "--text", "reason", "-"],
            ),
            (
                &["scratch", "add", "--title", "Noted"],
                "`scratch edit <entry> --text body -`",
                &["scratch", "edit", "Noted", "--text", "body", "-"],
            ),
        ] {
            let scratch_made = args[0] == "scratch";
            let files = || {
                let mut all = String::new();
                if scratch_made {
                    all.push_str(&scratch_text(&fx, "Noted"));
                }
                for key in ["l/l", "m/m"] {
                    for rel in entry_files(&fx, key) {
                        all.push_str(&std::fs::read_to_string(fx.root.join(rel)).unwrap());
                    }
                }
                all
            };
            let mut args = args.to_vec();
            if json {
                args.push("--json");
            }
            let out = session_stdin(&fx, &args, "STDINTEXT\n");
            let said = said_by(&out);
            assert_eq!(out.status.code(), Some(0), "{args:?}: {said}");
            assert_eq!(said.matches(NOT_READ).count(), 1, "{args:?}: {said}");
            assert!(
                said.contains("a loop or a script feeds it"),
                "{args:?}: {said}"
            );
            assert!(said.contains(form), "{args:?} {form}: {said}");
            if json {
                let v: serde_json::Value = serde_json::from_slice(&out.stdout)
                    .unwrap_or_else(|e| panic!("{args:?}: {e}: {said}"));
                let notes = v["notes"].as_array().unwrap();
                assert!(
                    notes.iter().any(|n| n.as_str().unwrap().contains(NOT_READ)),
                    "{args:?}: {said}"
                );
            }
            assert!(!files().contains("STDINTEXT"), "{args:?}: {}", files());

            if !scratch_made {
                commit_all(&fx);
            }
            let repaired = format!("REPAIRED by {}", repair[1..3].join(" "));
            let out = session_stdin(&fx, repair, &format!("{repaired}\n"));
            let said = said_by(&out);
            assert_eq!(out.status.code(), Some(0), "{repair:?}: {said}");
            assert!(!said.contains(NOT_READ), "{repair:?}: {said}");
            assert!(files().contains(&repaired), "{repair:?}: {}", files());
            // The lines that the verb wrote stay beside the text.
            for (verb, line) in [
                ("promote", format!("**Promoted from:** [[{first}]]")),
                ("supersede", format!("**Supersedes:** [[{second}]]")),
            ] {
                if args[1] == verb {
                    assert!(files().contains(&line), "{repair:?}: {}", files());
                }
            }
            if !scratch_made {
                commit_all(&fx);
            }
        }
    }
}

// A call that read its text, one that is refused, one for help, one with nothing on stdin, and
// `promote --to-file`, which writes no entry and takes no text, get no note. Neither does a call
// whose text came from a file, a JSON argument or an `@file`.
// mutation: the note is given on one of these.
#[test]
fn box_verbs_that_file_an_entry_give_no_note_when_no_text_was_lost() {
    let (fx, [first, second, third]) = filing_boxes();
    put(
        &fx,
        "entry.json",
        "{\"kind\": \"f\", \"title\": \"K\", \"body\": \"text\"}",
    );
    for (args, stdin, code) in [
        (
            &[
                "l", "add", "--kind", "f", "--title", "A", "--text", "body", "-",
            ][..],
            "STDINTEXT",
            0,
        ),
        (
            &["l", "add"],
            "{\"kind\": \"f\", \"title\": \"B\", \"body\": \"text\"}",
            0,
        ),
        (&["l", "add", "--kind", "f", "--title", "C"], "", 0),
        (
            &["l", "add", "--kind", "none", "--title", "D"],
            "STDINTEXT",
            2,
        ),
        (&["l", "add", "--help"], "STDINTEXT", 0),
        (&["l", "add", "@entry.json"], "STDINTEXT", 0),
        (
            &[
                "l", "add", "--kind", "f", "--title", "H", "--text", "body", "NOTES.md",
            ],
            "STDINTEXT",
            0,
        ),
        (
            &[
                "l",
                "add",
                "{\"kind\": \"f\", \"title\": \"I\", \"body\": \"text\"}",
            ],
            "STDINTEXT",
            0,
        ),
        (
            &[
                "scratch", "add", "--title", "J", "--text", "body", "NOTES.md",
            ],
            "STDINTEXT",
            0,
        ),
        (
            &["l", "promote", &first, "--to-file", "NOTES.md"],
            "STDINTEXT",
            0,
        ),
        (&["l", "promote", &first, "--to", "m"], "STDINTEXT", 2),
        (
            &[
                "l",
                "supersede",
                &second,
                "--title",
                "E",
                "--text",
                "body",
                "-",
            ],
            "STDINTEXT",
            0,
        ),
        (
            &["l", "reaffirm", &third, "--text", "reason", "-"],
            "STDINTEXT",
            0,
        ),
        (&["l", "reaffirm", "nothing-here"], "STDINTEXT", 2),
        (
            &["scratch", "add", "--title", "F", "--text", "body", "-"],
            "STDINTEXT",
            0,
        ),
        (&["scratch", "add", "--title", "G"], "", 0),
        (&["scratch", "add", "--help"], "STDINTEXT", 0),
    ] {
        let out = session_stdin(&fx, args, stdin);
        let said = said_by(&out);
        assert_eq!(out.status.code(), Some(code), "{args:?}: {said}");
        assert!(!said.contains(NOT_READ), "{args:?}: {said}");
    }
}

// A JSON argument without a body does not stand for the text, and an entry that was filed but not
// committed (exit 1) lost its text too.
// mutation: any JSON argument silences the note, or only exit 0 gives it.
#[test]
fn box_add_notes_a_lost_text_beside_json_without_a_body_and_after_a_failed_commit() {
    let (fx, _) = filing_boxes();
    let args = ["l", "add", "{\"kind\": \"f\", \"title\": \"Bare\"}"];
    let out = session_stdin(&fx, &args, "STDINTEXT\n");
    let said = said_by(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert_eq!(said.matches(NOT_READ).count(), 1, "{said}");

    let readme = "docs/boxes/m/m/readme.md";
    let text_of = std::fs::read_to_string(fx.root.join(readme)).unwrap();
    put(
        &fx,
        readme,
        &text_of.replace(
            "lifetime: ledger\n",
            "lifetime: ledger\ncommit: new-entries\n",
        ),
    );
    commit_all(&fx);
    let hooks = fx.state.path().join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let hook = hooks.join("pre-commit");
    std::fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    git(
        &fx.root,
        &["config", "core.hooksPath", hooks.to_str().unwrap()],
    );
    let args = ["m", "add", "--kind", "f", "--title", "Uncommitted"];
    let out = session_stdin(&fx, &args, "STDINTEXT\n");
    let said = said_by(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert_eq!(entry_files(&fx, "m/m").len(), 1, "{said}");
    assert_eq!(said.matches(NOT_READ).count(), 1, "{said}");
}

// A call that read stdin, a call that is refused and a call for help get no note, and neither does
// a call with nothing on stdin.
// mutation: the note is given without bytes, on a refusal, or on a call that read them.
#[test]
fn box_verbs_give_no_note_when_nothing_waits_or_nothing_was_done() {
    let fx = flow_box(&["First", "Second"]);
    let a = scratch_entry(&fx, "A");
    let b = scratch_entry(&fx, "B");
    for (args, stdin, code) in [
        (&["l", "now", "First", "-"][..], "STDINTEXT", 0),
        (&["l", "now", "First"], "{\"text\": \"by stdin\"}", 0),
        (
            &["l", "now", "First", "--text", "body", "-"],
            "STDINTEXT",
            0,
        ),
        (&["l", "close", "First"], "{\"status\": \"fixed\"}", 0),
        (
            &["l", "close", "Second", "fixed", "--text", "reason", "-"],
            "STDINTEXT",
            0,
        ),
        (&["l", "close", "Second", "fixed"], "STDINTEXT", 2),
        (&["l", "now", "nothing-here", "words"], "STDINTEXT", 2),
        (&["l", "close", "--help"], "STDINTEXT", 0),
        (
            &["scratch", "edit", &a, "--text", "body", "-"],
            "new body",
            0,
        ),
        (&["scratch", "close", &a, "done", "-"], "because", 0),
        (&["scratch", "close", &a, "done"], "STDINTEXT", 2),
        (&["scratch", "edit", &a, "--title", "T"], "STDINTEXT", 2),
        (&["scratch", "close", "--help"], "STDINTEXT", 0),
        (&["scratch", "edit", &b, "--title", "T"], "", 0),
        (&["scratch", "close", &b, "done", "words"], "", 0),
    ] {
        let out = session_stdin(&fx, args, stdin);
        let said = said_by(&out);
        assert_eq!(out.status.code(), Some(code), "{args:?}: {said}");
        assert!(!said.contains(NOT_READ), "{args:?}: {said}");
    }
}

// A loop that reads its rows from a file runs each verb with stdin on that file, and keeps them.
// mutation: a verb reads stdin without `-`, and the loop loses rows.
#[cfg(unix)]
#[test]
fn box_close_and_scratch_close_leave_the_rows_of_the_loop_that_runs_them() {
    let fx = flow_box(&["Row one", "Row two", "Row three"]);
    let keys = ["One", "Two", "Three"].map(|t| scratch_entry(&fx, t));
    let run = |line: &str, rows: &str| {
        let file = fx.state.path().join("rows");
        std::fs::write(&file, rows).unwrap();
        let mut sh = Command::new("sh");
        sh.arg("-c")
            .arg(format!(
                "while read -r row; do echo \"row $row\"; {line} || exit 1; done < \"$1\""
            ))
            .arg(env!("CARGO_BIN_EXE_codescout"))
            .arg(&file)
            .current_dir(&fx.root);
        for (name, value) in session_command(&fx, &[]).get_envs() {
            match value {
                Some(value) => sh.env(name, value),
                None => sh.env_remove(name),
            };
        }
        let out = sh.output().unwrap();
        let said = said_by(&out);
        assert!(out.status.success(), "{line}: {said}");
        assert_eq!(said.matches("row ").count(), 3, "{line}: {said}");
        // Rows wait after the first and the second call, and none after the third.
        assert_eq!(said.matches(NOT_READ).count(), 2, "{line}: {said}");
    };
    let rows = "Row one\nRow two\nRow three\n";
    run("\"$0\" box l now \"$row\" checked", rows);
    run("\"$0\" box l close \"$row\" fixed", rows);
    assert_eq!(flow_entries(&fx).matches("status: fixed").count(), 3);
    let rows = format!("{}\n", keys.join("\n"));
    run("\"$0\" box scratch edit \"$row\" --title checked", &rows);
    run("\"$0\" box scratch close \"$row\" done", &rows);
    for key in &keys {
        assert!(scratch_text(&fx, key).contains("[done"), "{key}");
    }
}

// A stdin that stays open and idle costs seconds at most.
// mutation: a verb that does not read stdin waits for its end.
#[cfg(unix)]
#[test]
fn box_verbs_do_not_wait_for_an_idle_stdin() {
    use std::process::Stdio;
    let fx = flow_box(&["First"]);
    let a = scratch_entry(&fx, "A");
    for args in [
        &["l", "now", "First", "words"][..],
        &["l", "close", "First", "fixed", "because"],
        &["scratch", "edit", &a, "--title", "T"],
        &["scratch", "close", &a, "done"],
    ] {
        let mut child = session_command(&fx, args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let held = child.stdin.take().unwrap();
        let started = std::time::Instant::now();
        while child.try_wait().unwrap().is_none() {
            assert!(
                started.elapsed().as_secs() < 15,
                "{args:?}: an idle stdin blocks the call"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        drop(held);
        let out = child.wait_with_output().unwrap();
        let said = said_by(&out);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {said}");
        assert!(!said.contains(NOT_READ), "{args:?}: {said}");
    }
}

// The help of each changed verb shows its new forms.
#[test]
fn box_help_shows_the_forms_that_read_the_words_and_the_dash() {
    let fx = flow_box(&["First"]);
    for (args, form) in [
        (
            &["l", "help", "close"][..],
            "close <entry> <status> [WORDS|-]",
        ),
        (&["l", "help", "now"], "now <entry> [WORDS|-]"),
        (
            &["scratch", "--help"],
            "close <entry> done|dropped [WORDS|-]",
        ),
    ] {
        let out = boxed_stdin(&fx, args, "");
        assert!(said_by(&out).contains(form), "{args:?}: {}", said_by(&out));
    }
}

// `--attach` alone follows the same stdin rule as every other `edit` flag: without `-` it leaves
// stdin unread (emits the note when bytes wait, never eats loop rows, never blocks on an open idle
// pipe), and with `-` it reads the JSON change on stdin and attaches the file atomically.
#[cfg(unix)]
#[test]
fn box_edit_attach_leaves_stdin_unread_without_dash_and_merges_with_dash() {
    use std::process::Stdio;

    // 1. `--attach` with and without `-` when JSON waits on stdin.
    for dash in [true, false] {
        let fx = flow_box(&["First"]);
        let attach = fx.state.path().join("note.txt");
        std::fs::write(&attach, "evidence\n").unwrap();
        let attach_s = attach.to_str().unwrap();
        let mut args = vec!["l", "edit", "First", "--attach", attach_s];
        if dash {
            args.push("-");
        }
        let out = boxed_stdin(&fx, &args, "{\"old\": \"Alpha\", \"new\": \"Gamma\"}\n");
        let said = said_by(&out);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {said}");
        let file = flow_entries(&fx);
        assert_eq!(file.contains("Gamma beta"), dash, "{args:?}: {file}");
        let key = entry_files(&fx, "l/l")[0]
            .rsplit('/')
            .next()
            .unwrap()
            .strip_suffix(".md")
            .unwrap()
            .to_string();
        assert!(
            fx.root
                .join(format!("docs/boxes/l/l/files/{key}/note.txt"))
                .is_file(),
            "{said}"
        );
        assert_eq!(
            said.matches(NOT_READ).count(),
            usize::from(!dash),
            "{args:?}: {said}"
        );
    }

    // 2. `--attach` alone inside a `while read` loop leaves every row for the loop.
    let fx = flow_box(&["Row one", "Row two", "Row three"]);
    let attach = fx.state.path().join("loop.txt");
    std::fs::write(&attach, "payload\n").unwrap();
    let rows = fx.state.path().join("rows");
    std::fs::write(&rows, "Row one\nRow two\nRow three\n").unwrap();
    let mut sh = Command::new("sh");
    sh.arg("-c")
        .arg("while read -r row; do echo \"row $row\"; \"$0\" box l edit \"$row\" --attach \"$2\" || exit 1; done < \"$1\"")
        .arg(env!("CARGO_BIN_EXE_codescout"))
        .arg(&rows)
        .arg(&attach)
        .current_dir(&fx.root);
    for (name, value) in box_command(&fx, &fx.root, None, &[]).get_envs() {
        match value {
            Some(value) => sh.env(name, value),
            None => sh.env_remove(name),
        };
    }
    let out = sh.output().unwrap();
    let said = said_by(&out);
    assert!(out.status.success(), "{said}");
    assert_eq!(said.matches("row Row ").count(), 3, "{said}");
    assert_eq!(said.matches("attached: ").count(), 3, "{said}");
    assert_eq!(said.matches(NOT_READ).count(), 2, "{said}");

    // 3. `--attach` alone with an open idle pipe on stdin does not block.
    let fx = flow_box(&["First"]);
    let attach = fx.state.path().join("idle.txt");
    std::fs::write(&attach, "idle\n").unwrap();
    let mut child = box_command(
        &fx,
        &fx.root,
        None,
        &["l", "edit", "First", "--attach", attach.to_str().unwrap()],
    )
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .unwrap();
    let held = child.stdin.take().unwrap();
    let started = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        assert!(
            started.elapsed().as_secs() < 15,
            "an idle stdin blocks `edit --attach`"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    drop(held);
    let out = child.wait_with_output().unwrap();
    let said = said_by(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(!said.contains(NOT_READ), "{said}");
    assert!(said.contains("attached: "), "{said}");
}

// A refused `box edit --attach F --hidden` leaves `.gitignore` and `.hidden/` untouched and makes
// no commit; a valid call still appends `.hidden/` to `.gitignore` and attaches the file.
#[test]
fn box_edit_attach_hidden_leaves_gitignore_unchanged_when_refused_and_updates_when_valid() {
    let fx = fixture();
    opt_in_with(&fx, "/.codescout/derived.db*\n");
    box_with_verb_in(
        &fx,
        "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, working: open, fixed: terminal}\ninitial_status: open\n---\nReadme.\n",
        "none",
        "",
    );
    let add = boxed_stdin(
        &fx,
        &[
            "l", "add", "--kind", "f", "--title", "First", "--text", "body", "-",
        ],
        "Alpha beta.\n",
    );
    assert!(add.status.success(), "{}", said_by(&add));
    commit_all(&fx);
    let config_excludes = Command::new("git")
        .arg("-C")
        .arg(&fx.root)
        .args(["config", "core.excludesFile", "/dev/null"])
        .status()
        .unwrap();
    assert!(config_excludes.success());
    assert_eq!(
        git(&fx.root, &["config", "--get", "core.excludesFile"]),
        "/dev/null"
    );

    let head_before = git(&fx.root, &["rev-parse", "HEAD"]);
    let ignore_before = std::fs::read_to_string(fx.root.join(".gitignore")).unwrap();
    assert!(!ignore_before.contains(".hidden/"), "{ignore_before}");
    let attach = fx.state.path().join("secret.bin");
    std::fs::write(&attach, "secret bytes\n").unwrap();
    let attach_s = attach.to_str().unwrap();

    // 1. `--title T2 --old <absent> --new x --attach F --hidden`: refused (exit 2), `.gitignore`
    //    unchanged, no commit, no `.hidden/` folder.
    let out = boxed_stdin(
        &fx,
        &[
            "l", "edit", "First", "--title", "T2", "--old", "ABSENT", "--new", "x", "--attach",
            attach_s, "--hidden",
        ],
        "",
    );
    let said = said_by(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(said.contains("not found"), "{said}");
    assert_eq!(
        std::fs::read_to_string(fx.root.join(".gitignore")).unwrap(),
        ignore_before,
        "{said}"
    );
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head_before);
    assert_eq!(git(&fx.root, &["status", "--porcelain"]), "");
    assert!(!fx.root.join("docs/boxes/l/l/.hidden").exists());

    // 2. Undeclared field alongside `--attach F --hidden`: refused (exit 2), `.gitignore`
    //    unchanged, no commit, no `.hidden/` folder.
    let out = boxed_stdin(
        &fx,
        &[
            "l",
            "edit",
            "First",
            r#"{"fields": {"undeclared_field": "v"}}"#,
            "--attach",
            attach_s,
            "--hidden",
        ],
        "",
    );
    let said = said_by(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(said.contains("undeclared_field"), "{said}");
    assert_eq!(
        std::fs::read_to_string(fx.root.join(".gitignore")).unwrap(),
        ignore_before,
        "{said}"
    );
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head_before);
    assert_eq!(git(&fx.root, &["status", "--porcelain"]), "");
    assert!(!fx.root.join("docs/boxes/l/l/.hidden").exists());

    // 3. Valid `box l edit First --attach F --hidden`: appends `.hidden/` to `.gitignore` and
    //    attaches the file cleanly.
    let out = boxed_stdin(
        &fx,
        &["l", "edit", "First", "--attach", attach_s, "--hidden"],
        "",
    );
    let said = said_by(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    let ignore_after = std::fs::read_to_string(fx.root.join(".gitignore")).unwrap();
    assert_eq!(ignore_after, format!("{ignore_before}.hidden/\n"));
    let key = said.lines().next().unwrap().trim();
    assert!(
        fx.root
            .join(format!("docs/boxes/l/l/.hidden/{key}/secret.bin"))
            .is_file(),
        "{said}"
    );
    assert!(
        said.contains("added the line .hidden/ to .gitignore"),
        "{said}"
    );
}

// `check_hidden`'s scratch `git init` / `git config` must scrub `GIT_COMMON_DIR` (and the rest of
// `GIT_REDIRECTING_ENV`), so an inherited `GIT_COMMON_DIR` never writes into an outer repo's config.
#[test]
fn box_edit_attach_hidden_does_not_leak_git_common_dir_into_outer_repo() {
    let fx = fixture();
    opt_in_with(&fx, "/.codescout/derived.db*\n");
    box_with_verb_in(
        &fx,
        "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, working: open, fixed: terminal}\ninitial_status: open\n---\nReadme.\n",
        "none",
        "",
    );
    let add = boxed_stdin(
        &fx,
        &[
            "l", "add", "--kind", "f", "--title", "First", "--text", "body", "-",
        ],
        "Alpha beta.\n",
    );
    assert!(add.status.success(), "{}", said_by(&add));
    commit_all(&fx);
    // Set `core.excludesFile` AFTER `box_with_verb_in` / `commit_all` so `scratch_override_after_append`
    // genuinely runs `git config core.excludesFile ...` inside the scratch repo.
    let config_excludes = Command::new("git")
        .arg("-C")
        .arg(&fx.root)
        .args(["config", "core.excludesFile", "/dev/null"])
        .status()
        .unwrap();
    assert!(config_excludes.success());
    assert_eq!(
        git(&fx.root, &["config", "--get", "core.excludesFile"]),
        "/dev/null"
    );

    // Separate outer git repository whose `.git` is passed via `GIT_COMMON_DIR`.
    let outer = fx.state.path().join("outer-repo");
    std::fs::create_dir_all(&outer).unwrap();
    let init = Command::new("git")
        .arg("-C")
        .arg(&outer)
        .args(["init", "-q"])
        .status()
        .unwrap();
    assert!(init.success());
    let outer_git = outer.join(".git");
    let outer_config_path = outer_git.join("config");
    let outer_config_before = std::fs::read(&outer_config_path).unwrap();

    let ignore_before = std::fs::read_to_string(fx.root.join(".gitignore")).unwrap();
    let attach = fx.state.path().join("secret.bin");
    std::fs::write(&attach, "secret bytes\n").unwrap();

    let mut cmd = box_command(
        &fx,
        &fx.root,
        None,
        &[
            "l",
            "edit",
            "First",
            "--old",
            "ABSENT",
            "--new",
            "x",
            "--attach",
            attach.to_str().unwrap(),
            "--hidden",
        ],
    );
    cmd.env("GIT_COMMON_DIR", &outer_git);
    let out = cmd.output().unwrap();
    let said = said_by(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(said.contains("not found"), "{said}");
    assert_eq!(
        std::fs::read(&outer_config_path).unwrap(),
        outer_config_before,
        "GIT_COMMON_DIR leaked into outer repo's .git/config"
    );
    assert_eq!(
        std::fs::read_to_string(fx.root.join(".gitignore")).unwrap(),
        ignore_before
    );
    assert!(!fx.root.join("docs/boxes/l/l/.hidden").exists());
}

#[test]
fn box_reaffirm_with_address_qualified_distinct_from_clears_cross_box_anchor_clash_and_both_suspects(
) {
    let fx = bare_repo_fixture();
    opt_in_with(&fx, "/.codescout/derived.db*\n");
    let root = &fx.root;
    git(root, &["config", "user.name", "t"]);
    git(root, &["config", "user.email", "t@example.com"]);
    git(root, &["config", "commit.gpgsign", "false"]);

    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("src/shared.rs"),
        "pub fn shared() -> u32 {\n    1\n}\n",
    )
    .unwrap();
    commit_all(&fx);

    let commit_if_dirty = |fx: &Fixture| {
        if !git(&fx.root, &["status", "--porcelain"]).trim().is_empty() {
            commit_all(fx);
        }
    };

    assert_eq!(
        boxed(&fx, &["new", "laws", "--title", "Laws"])
            .status
            .code(),
        Some(0)
    );
    assert_eq!(
        boxed(&fx, &["new", "adr", "--title", "ADR"]).status.code(),
        Some(0)
    );
    commit_if_dirty(&fx);

    // File a law in `knowledge/laws` anchored on `src/shared.rs`.
    let law_add = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/laws",
            "add",
            "--kind",
            "law",
            "--title",
            "Shared file invariant",
            "--anchor",
            "src/shared.rs",
            "--text",
            "body",
            "-",
        ],
        "Shared file keeps its invariant.\n",
    );
    assert_eq!(law_add.status.code(), Some(0), "{}", text(&law_add.stdout));
    let law_json: serde_json::Value = serde_json::from_slice(&law_add.stdout).unwrap();
    let law_key = law_json["key"].as_str().unwrap().to_owned();
    let law_path = root.join(law_json["path"].as_str().unwrap());
    commit_if_dirty(&fx);

    // Create a pre-existing live ADR in `knowledge/adr` that ALSO anchors `src/shared.rs` without
    // a `**Relates to:**` link between them (reproducing two live cross-box entries sharing an anchor).
    let adr_key = "2026-12-20-shared-decision";
    let old_hash = std::fs::read_to_string(&law_path)
        .unwrap()
        .lines()
        .find_map(|l| l.split("sha256:").nth(1))
        .unwrap()
        .trim_end_matches('"')
        .trim_end_matches('\'')
        .trim()
        .to_owned();
    let adr_path = root.join(format!("docs/boxes/knowledge/adr/{adr_key}.md"));
    std::fs::write(
        &adr_path,
        format!(
            "---\nkind: entry\nentry_kind: decision\ntitle: Shared file decision\n\
             status: adopted\nstatus_since: 2026-12-20\ncreated: 2026-12-20\n\
             anchors:\n  - \"src/shared.rs sha256:{old_hash}\"\n\
             log:\n  - \"2026-12-20 adopted created codescout:test\"\n---\n\nDecision on shared file.\n"
        ),
    )
    .unwrap();
    commit_all(&fx);

    // Edit & commit `src/shared.rs` so BOTH entries become suspect.
    std::fs::write(
        root.join("src/shared.rs"),
        "pub fn shared() -> u32 {\n    2\n}\n",
    )
    .unwrap();
    commit_all(&fx);

    // 1. Plain `reaffirm` refuses because `knowledge/laws/<law_key>` also anchors `src/shared.rs`.
    let plain = boxed(&fx, &["knowledge/adr", "reaffirm", adr_key]);
    let plain_txt = text(&plain.stdout);
    assert_eq!(plain.status.code(), Some(2), "{plain_txt}");
    assert!(
        plain_txt.contains(&format!(
            "codescout box knowledge/adr reaffirm {adr_key} --distinct-from {law_key}"
        )),
        "{plain_txt}"
    );

    // 2. Wrong collection prefix in `--distinct-from` MUST refuse honestly and name the actual box.
    let wrong_df = boxed(
        &fx,
        &[
            "knowledge/adr",
            "reaffirm",
            adr_key,
            "--distinct-from",
            &format!("knowledge/adr/{law_key}"),
        ],
    );
    let wrong_txt = text(&wrong_df.stdout);
    assert_eq!(wrong_df.status.code(), Some(2), "{wrong_txt}");
    assert!(
        wrong_txt.contains("lives in `knowledge/laws`")
            && wrong_txt.contains("`knowledge/adr`")
            && wrong_txt.contains(&law_key),
        "wrong collection --distinct-from must explain actual collection: {wrong_txt}"
    );

    // 3. `reaffirm --distinct-from <box>/<collection>/<key>` MUST succeed, emit `understood:`,
    //    re-hash `src/shared.rs`, and persist `**Relates to:** [[<law_key>]]` on disk!
    let qualified_law = format!("knowledge/laws/{law_key}");
    let reaff_adr = boxed(
        &fx,
        &[
            "knowledge/adr",
            "reaffirm",
            adr_key,
            "--distinct-from",
            &qualified_law,
        ],
    );
    let reaff_adr_txt = text(&reaff_adr.stdout);
    assert_eq!(
        reaff_adr.status.code(),
        Some(0),
        "reaffirm --distinct-from <box>/<collection>/<key> must succeed: {reaff_adr_txt}"
    );
    assert!(
        reaff_adr_txt.contains(&format!(
            "understood: distinct_from: {qualified_law} read as {law_key}"
        )),
        "reaffirm must print understood note: {reaff_adr_txt}"
    );
    let adr_after = std::fs::read_to_string(&adr_path).unwrap();
    assert!(
        adr_after.contains(&format!("**Relates to:** [[{law_key}]]")),
        "reaffirm must persist **Relates to:** [[{law_key}]]:\n{adr_after}"
    );
    assert!(
        !adr_after.contains(&old_hash),
        "reaffirm must update stale anchor hash:\n{adr_after}"
    );

    // 4. Reaffirming the other entry (`knowledge/laws/<law_key>`) now succeeds WITHOUT even
    //    repeating `--distinct-from`, clearing suspect on BOTH entries!
    let reaff_law = boxed(&fx, &["knowledge/laws", "reaffirm", &law_key]);
    let reaff_law_txt = text(&reaff_law.stdout);
    assert_eq!(
        reaff_law.status.code(),
        Some(0),
        "second entry reaffirm must succeed via symmetric relates_to: {reaff_law_txt}"
    );
    let law_after = std::fs::read_to_string(&law_path).unwrap();
    assert!(
        !law_after.contains(&old_hash),
        "second entry anchor hash must be updated:\n{law_after}"
    );
    commit_if_dirty(&fx);

    // 5. `add --distinct-from <box>/<collection>/<key>` also resolves cleanly with `understood:`.
    let add_qual = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/adr",
            "add",
            "--kind",
            "decision",
            "--title",
            "Third orthogonal decision",
            "--anchor",
            "src/shared.rs",
            "--distinct-from",
            &qualified_law,
            "--distinct-from",
            &format!("knowledge/adr/{adr_key}"),
            "--text",
            "body",
            "-",
        ],
        "Orthogonal third rule.\n",
    );
    let add_qual_txt = text(&add_qual.stdout);
    assert_eq!(
        add_qual.status.code(),
        Some(0),
        "add --distinct-from <box>/<collection>/<key> must succeed: {add_qual_txt}"
    );
    let add_j: serde_json::Value = serde_json::from_slice(&add_qual.stdout).unwrap();
    let add_understood: Vec<&str> = add_j["understood"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str())
        .collect();
    assert!(
        add_understood
            .contains(&format!("distinct_from: {qualified_law} read as {law_key}").as_str()),
        "add JSON must include understood note: {add_j}"
    );
    let third_key = add_j["key"].as_str().unwrap().to_owned();
    commit_if_dirty(&fx);

    // 6. `edit --distinct-from <box>/<collection>/<key>` and `supersede --distinct-from <box>/<collection>/<key>`
    //    also normalize cleanly with `understood:`.
    let edit_qual = boxed(
        &fx,
        &[
            "--json",
            "knowledge/adr",
            "edit",
            &third_key,
            "--title",
            "Third orthogonal decision revised",
            "--distinct-from",
            &qualified_law,
        ],
    );
    let edit_qual_txt = text(&edit_qual.stdout);
    assert_eq!(
        edit_qual.status.code(),
        Some(0),
        "edit --distinct-from <box>/<collection>/<key> must succeed: {edit_qual_txt}"
    );
    let edit_j: serde_json::Value = serde_json::from_slice(&edit_qual.stdout).unwrap();
    assert!(
        edit_j["understood"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|v| v.as_str()
                == Some(&format!("distinct_from: {qualified_law} read as {law_key}"))),
        "edit JSON must include understood note: {edit_j}"
    );
    commit_if_dirty(&fx);

    let sup_qual = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/adr",
            "supersede",
            &third_key,
            "--title",
            "Third orthogonal decision v2",
            "--anchor",
            "src/shared.rs",
            "--distinct-from",
            &qualified_law,
            "--distinct-from",
            &format!("knowledge/adr/{adr_key}"),
            "--text",
            "body",
            "-",
        ],
        "Superseding third rule.\n",
    );
    let sup_qual_txt = text(&sup_qual.stdout);
    assert_eq!(
        sup_qual.status.code(),
        Some(0),
        "supersede --distinct-from <box>/<collection>/<key> must succeed: {sup_qual_txt}"
    );
    let sup_j: serde_json::Value = serde_json::from_slice(&sup_qual.stdout).unwrap();
    assert!(
        sup_j["understood"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|v| v.as_str()
                == Some(&format!("distinct_from: {qualified_law} read as {law_key}"))),
        "supersede JSON must include understood note: {sup_j}"
    );
    let sup_key = sup_j["key"].as_str().unwrap().to_owned();
    commit_if_dirty(&fx);

    // 7. Multiple clashing entries + explicit `--distinct-from` on the second `reaffirm`:
    //    file a second law in a third box (`policy/rules`) on `src/shared.rs` without `Relates to`,
    //    edit & commit `src/shared.rs`, then reaffirm `policy/rules` passing explicit
    //    `<box>/<collection>/<key>` `--distinct-from` flags for ALL clashing peers, AND reaffirm
    //    `knowledge/laws` with explicit `--distinct-from policy/rules/<rule_key>`!
    std::fs::create_dir_all(root.join("docs/boxes/policy/rules")).unwrap();
    std::fs::write(
        root.join("docs/boxes/policy/readme.md"),
        "---\nkind: box\ntitle: Policy\n---\nPolicy.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/boxes/policy/rules/readme.md"),
        "---\nkind: collection\ntitle: Rules\nlifetime: ledger\nentry_kinds: [law]\n\
         anchored_kinds: [law]\njudged_kinds: [law]\n\
         statuses: {active: open, retired: terminal}\ninitial_status: active\n---\nRules.\n",
    )
    .unwrap();
    let rule_key = "2026-12-21-shared-rule";
    let cur_hash = std::fs::read_to_string(&law_path)
        .unwrap()
        .lines()
        .find_map(|l| l.split("sha256:").nth(1))
        .unwrap()
        .trim_end_matches('"')
        .trim_end_matches('\'')
        .trim()
        .to_owned();
    let rule_path = root.join(format!("docs/boxes/policy/rules/{rule_key}.md"));
    std::fs::write(
        &rule_path,
        format!(
            "---\nkind: entry\nentry_kind: law\ntitle: Shared policy rule\n\
             status: active\nstatus_since: 2026-12-21\ncreated: 2026-12-21\n\
             anchors:\n  - \"src/shared.rs sha256:{cur_hash}\"\n\
             log:\n  - \"2026-12-21 active created codescout:test\"\n---\n\nPolicy rule on shared file.\n"
        ),
    )
    .unwrap();
    commit_if_dirty(&fx);

    std::fs::write(
        root.join("src/shared.rs"),
        "pub fn shared() -> u32 {\n    3\n}\n",
    )
    .unwrap();
    commit_if_dirty(&fx);

    // Reaffirm `policy/rules/2026-12-21-shared-rule` with multiple qualified `--distinct-from` flags.
    let multi_reaff = boxed(
        &fx,
        &[
            "policy/rules",
            "reaffirm",
            rule_key,
            "--distinct-from",
            &qualified_law,
            "--distinct-from",
            &format!("knowledge/adr/{adr_key}"),
            "--distinct-from",
            &format!("knowledge/adr/{sup_key}"),
        ],
    );
    let multi_txt = text(&multi_reaff.stdout);
    assert_eq!(
        multi_reaff.status.code(),
        Some(0),
        "reaffirm with multiple qualified --distinct-from flags must succeed: {multi_txt}"
    );
    assert!(
        multi_txt.contains(&format!(
            "understood: distinct_from: {qualified_law} read as {law_key}"
        )) && multi_txt.contains(&format!(
            "understood: distinct_from: knowledge/adr/{adr_key} read as {adr_key}"
        )) && multi_txt.contains(&format!(
            "understood: distinct_from: knowledge/adr/{sup_key} read as {sup_key}"
        )),
        "multi reaffirm must emit understood notes for all qualified peers: {multi_txt}"
    );
    let rule_after = std::fs::read_to_string(&rule_path).unwrap();
    assert!(
        rule_after.contains(&format!("**Relates to:** [[{law_key}]]"))
            && rule_after.contains(&format!("**Relates to:** [[{adr_key}]]"))
            && rule_after.contains(&format!("**Relates to:** [[{sup_key}]]")),
        "multi reaffirm must persist all relates_to links:\n{rule_after}"
    );

    // Second `reaffirm` on `knowledge/laws/<law_key>` WITH explicit qualified `--distinct-from`
    // also succeeds cleanly and persists `**Relates to:** [[2026-12-21-shared-rule]]`.
    let second_explicit = boxed(
        &fx,
        &[
            "knowledge/laws",
            "reaffirm",
            &law_key,
            "--distinct-from",
            &format!("policy/rules/{rule_key}"),
        ],
    );
    let second_txt = text(&second_explicit.stdout);
    assert_eq!(
        second_explicit.status.code(),
        Some(0),
        "second reaffirm with explicit qualified --distinct-from must succeed: {second_txt}"
    );
    assert!(
        second_txt.contains(&format!(
            "understood: distinct_from: policy/rules/{rule_key} read as {rule_key}"
        )),
        "{second_txt}"
    );
    let law_final = std::fs::read_to_string(&law_path).unwrap();
    assert!(
        law_final.contains(&format!("**Relates to:** [[{rule_key}]]")),
        "second reaffirm must persist explicit distinct_from link:\n{law_final}"
    );
    commit_if_dirty(&fx);

    // 8. CLI `edit --unrel` reading from disk: removes a stale bare link via qualified address
    //    even after the target entry has been deleted from disk!
    let doomed_add = boxed_stdin_slice2(
        &fx,
        &[
            "--json",
            "knowledge/laws",
            "add",
            "--kind",
            "law",
            "--title",
            "Temporary law to delete",
            "--text",
            "body",
            "-",
        ],
        "Temporary.\n",
    );
    assert_eq!(
        doomed_add.status.code(),
        Some(0),
        "{}",
        text(&doomed_add.stdout)
    );
    let doomed_j: serde_json::Value = serde_json::from_slice(&doomed_add.stdout).unwrap();
    let doomed_key = doomed_j["key"].as_str().unwrap().to_owned();
    let doomed_path = root.join(doomed_j["path"].as_str().unwrap());
    commit_if_dirty(&fx);

    // Link `law_key` -> `knowledge/laws/<doomed_key>` via `edit --relates-to`.
    let link_doomed = boxed(
        &fx,
        &[
            "knowledge/laws",
            "edit",
            &law_key,
            "--relates-to",
            &format!("knowledge/laws/{doomed_key}"),
        ],
    );
    assert_eq!(
        link_doomed.status.code(),
        Some(0),
        "{}",
        text(&link_doomed.stdout)
    );
    assert!(
        std::fs::read_to_string(&law_path)
            .unwrap()
            .contains(&format!("**Relates to:** [[{doomed_key}]]")),
        "linked target must be written on disk"
    );

    // Delete the target file so `doomed_key` is gone, then remove the stale link using qualified
    // `--unrel relates_to=knowledge/laws/<doomed_key>` reading `law_key` from disk.
    std::fs::remove_file(&doomed_path).unwrap();
    commit_if_dirty(&fx);
    let unrel_gone = boxed(
        &fx,
        &[
            "knowledge/laws",
            "edit",
            &law_key,
            "--unrel",
            &format!("relates_to=knowledge/laws/{doomed_key}"),
        ],
    );
    let unrel_txt = text(&unrel_gone.stdout);
    assert_eq!(
        unrel_gone.status.code(),
        Some(0),
        "edit --unrel of deleted target by qualified address must succeed: {unrel_txt}"
    );
    assert!(
        unrel_txt.contains(&format!(
            "understood: relates_to: knowledge/laws/{doomed_key} read as {doomed_key}"
        )),
        "{unrel_txt}"
    );
    assert!(
        !std::fs::read_to_string(&law_path)
            .unwrap()
            .contains(&format!("[[{doomed_key}]]")),
        "stale link to deleted target must be removed from disk"
    );
}

// ---- the remedies of the common refusals ------------------------------------------------------

const HINTED: &str = "---\ntitle: H\nlifetime: ledger\nentry_kinds: [note]\nfields: {claimed_by: {type: scalar}, related: {type: list}}\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nBody.\n";

/// The collections `q/bugs` and `q/notes` of a committed repository, with one entry in `q/notes`.
fn hinted_boxes(fx: &Fixture) -> String {
    opt_in(fx);
    identity_repo(fx);
    collection_at(fx, "q/bugs", HINTED);
    collection_at(fx, "q/notes", HINTED);
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "first"]);
    let body = body_file(fx, "body\n");
    let out = boxed(
        fx,
        &[
            "q/notes",
            "add",
            "--title",
            "Cache policy",
            "--kind",
            "note",
            "--text",
            "body",
            &body,
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    entry_files(fx, "q/notes")[0]
        .rsplit('/')
        .next()
        .unwrap()
        .trim_end_matches(".md")
        .to_string()
}

#[test]
fn an_entry_typed_as_part_of_the_box_names_the_order_that_works() {
    let fx = fixture();
    let key = hinted_boxes(&fx);
    let typed = format!("q/notes/{key}");
    for (args, order) in [
        (
            &["edit", "--status", "done"][..],
            format!("codescout box q/notes edit {key} …\n"),
        ),
        // A verb that takes no entry is not given one.
        (&["list"][..], "codescout box q/notes list\n".to_string()),
        // `end` would end the whole stream, and an unknown word is no call: the box alone.
        (&["end"][..], "codescout box q/notes\n".to_string()),
        (&["nosuch"][..], "codescout box q/notes\n".to_string()),
    ] {
        let out = boxed(&fx, &[&[typed.as_str()][..], args].concat());
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {stdout}");
        assert!(
            stdout.contains("\"q/notes\" is a collection") && stdout.contains(&order),
            "{args:?}: {stdout}"
        );
    }
    // With no verb there is one meaning: the entry is shown.
    let out = boxed(&fx, &[&typed]);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("Cache policy"), "{stdout}");
    assert!(
        stdout.contains(&format!("as `box q/notes show {key}`")),
        "{stdout}"
    );
    // Help is help for any key.
    for args in [&["--help"][..], &["edit", "--help"][..], &["help"][..]] {
        let out = boxed(&fx, &[&[typed.as_str()][..], args].concat());
        assert_eq!(
            out.status.code(),
            Some(0),
            "{args:?}: {}",
            text(&out.stdout)
        );
    }
    // `find --meaning` has its own path.
    let stdout = text(&boxed(&fx, &[&typed, "find", "--meaning", "x"]).stdout);
    assert!(
        stdout.contains("codescout box q/notes find …\n"),
        "{stdout}"
    );
    // No collection in front: the plain refusal.
    let stdout = text(&boxed(&fx, &["q/nothing/x", "list"]).stdout);
    assert!(stdout.contains("has a readme"), "{stdout}");
    assert!(!stdout.contains("is a collection"), "{stdout}");
}

#[test]
fn an_unknown_flag_names_what_does_the_job() {
    let fx = fixture();
    let key = hinted_boxes(&fx);
    for (args, remedy) in [
        (
            &["edit", &key, "--claimed_by", "me"][..],
            r#"'{"fields":{"claimed_by":"…"}}'"#,
        ),
        (
            &["edit", &key, "--claimed-by", "me"][..],
            r#"'{"fields":{"claimed_by":"…"}}'"#,
        ),
        (&["edit", &key, "--topics", "x"][..], "--tag <t>"),
        (
            &["edit", &key, "--insert", "x"][..],
            "`edit` takes --old, --new",
        ),
        (
            &["edit", &key, "--related", "x"][..],
            r#"'{"fields":{"related":["…"]}}'"#,
        ),
        // No kind of this collection holds anchors, so `reaffirm` is not offered.
        (
            &["edit", &key, "--anchor", "x"][..],
            "`edit` takes --old, --new",
        ),
        (&["reaffirm", &key, "--note", "why"][..], "--text reason -"),
        (
            &["close", &key, "done", "--note", "why"][..],
            "--text reason -",
        ),
    ] {
        let out = boxed(&fx, &[&["q/notes"][..], args].concat());
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {stdout}");
        assert!(stdout.contains(remedy), "{args:?}: {stdout}");
    }
    collection_at(&fx, "q/laws", &HINTED.replace("[note]", "[decision]"));
    let out = boxed(&fx, &["q/laws", "edit", "e", "--anchor", "x"]);
    let stdout = text(&out.stdout);
    assert!(
        stdout.contains("reaffirm <entry> --anchor <target>"),
        "{stdout}"
    );
    // The printed JSON is accepted as it stands, with a value in place of the placeholder.
    let out = boxed(
        &fx,
        &["q/notes", "edit", &key, r#"{"fields":{"related":["x"]}}"#],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
}

#[test]
fn a_miss_in_one_collection_names_the_collection_that_holds_the_entry() {
    let fx = fixture();
    let key = hinted_boxes(&fx);
    for args in [
        &["q/bugs", "show", &key][..],
        &["q/bugs", "edit", &key, "--status", "done"][..],
        &["q/bugs", "reaffirm", &key][..],
    ] {
        let out = boxed(&fx, args);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {stdout}");
        assert!(
            stdout.contains(&format!("; found in q/notes: {key}")),
            "{args:?}: {stdout}"
        );
    }
    // A miss everywhere, and a fragment too short to search for, name no other collection.
    for wanted in ["zzz-nothing", "che"] {
        let stdout = text(&boxed(&fx, &["q/bugs", "show", wanted]).stdout);
        assert!(stdout.contains("no entry matches"), "{stdout}");
        assert!(!stdout.contains("found in"), "{stdout}");
    }
}

#[test]
fn outside_a_git_repository_the_refusal_names_project() {
    let fx = fixture();
    let outside = tempfile::tempdir().unwrap();
    let out = boxed_at(&fx, outside.path(), None, &["q/notes", "list"]);
    let stdout = text(&out.stdout);
    assert!(
        stdout.contains("pass --project <repo-root> right after 'box'"),
        "{stdout}"
    );
    // With `--project` given, that advice would be wrong.
    let elsewhere = outside.path().to_str().unwrap();
    let out = boxed(&fx, &["--project", elsewhere, "q/notes", "list"]);
    let stdout = text(&out.stdout);
    assert!(
        stdout.contains("is not inside a git repository"),
        "{stdout}"
    );
    assert!(!stdout.contains("pass --project"), "{stdout}");
}

// With no root ledger, a call with no box key carries `runtime/runtime`, which a collection named
// `runtime` elsewhere must not turn into an entry named `runtime`.
#[test]
fn a_call_with_no_box_key_is_not_read_as_an_entry_after_a_collection() {
    let fx = fixture();
    hinted_boxes(&fx);
    collection_at(&fx, "z/runtime", HINTED);
    for args in [&["find", "cache"][..], &["list", "--ready"][..]] {
        let out = boxed(&fx, args);
        let stdout = text(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {stdout}");
        assert!(!stdout.contains("is a collection"), "{args:?}: {stdout}");
    }
    let body = body_file(&fx, "body\n");
    let out = boxed(
        &fx,
        &[
            "add", "--title", "t", "--kind", "note", "--text", "body", &body,
        ],
    );
    let stdout = text(&out.stdout);
    assert!(!stdout.contains("is a collection"), "{stdout}");
}
