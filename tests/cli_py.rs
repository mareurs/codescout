//! `codescout py`: the runner that runs a Python script in the project's environment
//! (`src/cli/py/run.rs`).
//!
//! Each test spawns the real `codescout` binary in a throwaway git project, with its state
//! redirected into a scratch directory the way `tests/cli_call.rs` does. The environment is handed
//! to the child through `Command::env`, never set on the test process
//! (`docs/conventions/test-env-isolation.md`). Tests that need a virtual environment force the
//! `pip` installer (`python3 -m venv`), which works offline; no test installs a package from the
//! network.
//!
//! Run with: `cargo test --test cli_py`

// Windows: not run, the runner is untested there by design.
#![cfg(unix)]

use serde_json::Value;
use std::io::Write;
use std::process::{Command, Output, Stdio};

/// A project the runner resolves (`.git/` marks the repository root) and a scratch state directory
/// that holds everything the child would otherwise write under the developer's home.
struct Fixture {
    /// Keeps the project directory alive.
    _project: tempfile::TempDir,
    state: tempfile::TempDir,
    /// The directory the child runs in and the project root: `project/<name>`.
    root: std::path::PathBuf,
}

fn fixture() -> Fixture {
    fixture_named("proj")
}

/// A fixture whose project directory is called `name` (a name with a space tests the quoting).
fn fixture_named(name: &str) -> Fixture {
    let project = tempfile::tempdir().unwrap();
    let root = project.path().join(name);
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

/// `codescout py <args>` in the fixture project, with the `pip` installer forced, state
/// redirected and no embedder configured (the whole embedding env family is stripped and the
/// startup dotenv points at an empty file, so the machine's own settings cannot satisfy or defeat
/// an assertion).
fn py(fx: &Fixture, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_codescout"));
    cmd.arg("py")
        .args(args)
        .current_dir(&fx.root)
        .env("CODESCOUT_PY_INSTALLER", "pip")
        .env("XDG_STATE_HOME", fx.state.path())
        // The stamp key lives in the user cache directory: `XDG_CACHE_HOME` moves it on Linux and
        // `HOME` on macOS, so no test writes the developer's own key.
        .env("XDG_CACHE_HOME", fx.state.path().join("cache"))
        .env("HOME", fx.state.path())
        .env(
            "LIBRARIAN_WORKSPACE",
            fx.state.path().join("workspace.toml"),
        )
        .env("LIBRARIAN_DB", fx.state.path().join("catalog.db"))
        .env("CODESCOUT_ENV_FILE", fx.state.path().join("no-startup.env"))
        // An unreachable Qdrant, so the Qdrant-down path runs on every machine.
        .env("CODESCOUT_QDRANT_URL", "http://127.0.0.1:1")
        .env_remove("LIBRARIAN_EMBED_MODEL")
        .env_remove("LIBRARIAN_EMBED_URL")
        .env_remove("LIBRARIAN_EMBED_API_KEY")
        .env_remove("CODESCOUT_SESSION_ID")
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .stdin(Stdio::null());
    for name in codescout::config::embedding_env::all_names() {
        cmd.env_remove(name);
    }
    cmd
}

/// Run `cmd` with `input` on its stdin.
fn output_with_stdin(mut cmd: Command, input: &str) -> Output {
    let mut child = cmd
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

fn write_script(fx: &Fixture, name: &str, text: &str) {
    std::fs::write(fx.root.join(name), text).unwrap();
}

fn stdout_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// A directory that holds no executable, to stand in for a `PATH` with no `uv` and no `python3`.
fn empty_path_dir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

// mutation: exit 0 whatever the script's code was; print the script's stdout to stderr.
#[test]
fn a_script_file_runs_and_its_stdout_and_exit_code_pass_through() {
    let fx = fixture();
    write_script(&fx, "s.py", "print(\"hi\")\nraise SystemExit(3)\n");
    let out = py(&fx, &["s.py"]).output().unwrap();
    assert_eq!(out.status.code(), Some(3), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "hi\n");
}

// mutation: never pass `-` on to the interpreter; read the script from a file named `-`.
#[test]
fn a_script_on_stdin_runs() {
    let fx = fixture();
    let out = output_with_stdin(py(&fx, &["-"]), "print(1+1)\n");
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "2\n");
}

// mutation: split the arguments on spaces, or drop everything after the script path.
#[test]
fn arguments_reach_the_script() {
    let fx = fixture();
    write_script(
        &fx,
        "s.py",
        "import json, sys\nprint(json.dumps(sys.argv[1:]))\n",
    );
    let out = py(&fx, &["s.py", "a", "b c"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    let argv: Value = serde_json::from_str(stdout_of(&out).trim()).unwrap();
    assert_eq!(argv, serde_json::json!(["a", "b c"]));
}

// mutation: resolve the project from the working directory and ignore `--project`.
#[test]
fn project_names_the_environment_when_the_caller_runs_elsewhere() {
    let fx = fixture();
    let elsewhere = tempfile::tempdir().unwrap();
    let script = fx.root.join("s.py");
    std::fs::write(
        &script,
        "import os\nfrom codescout import doc\nprint(os.environ[\"CODESCOUT_PROJECT\"])\n\
         print(doc.find(kind=\"spec\")[\"count\"])\n",
    )
    .unwrap();
    let out = py(
        &fx,
        &[
            "--project",
            fx.root.to_str().unwrap(),
            script.to_str().unwrap(),
        ],
    )
    .current_dir(elsewhere.path())
    .output()
    .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    let stdout = stdout_of(&out);
    let mut lines = stdout.lines();
    assert_eq!(
        std::fs::canonicalize(lines.next().unwrap()).unwrap(),
        std::fs::canonicalize(&fx.root).unwrap()
    );
    assert_eq!(lines.next(), Some("0"));
    assert!(
        fx.root.join(".codescout/venv/stamp").is_file(),
        "the project's env was built"
    );
    assert!(
        !elsewhere.path().join(".codescout").exists(),
        "nothing was built in the caller's directory"
    );
}

// mutation: drop the arguments after `-`.
#[test]
fn a_script_on_stdin_gets_its_arguments() {
    let fx = fixture();
    let out = output_with_stdin(
        py(&fx, &["-", "x", "y z"]),
        "import json, sys\nprint(json.dumps(sys.argv))\n",
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    let argv: Value = serde_json::from_str(stdout_of(&out).trim()).unwrap();
    assert_eq!(argv, serde_json::json!(["-", "x", "y z"]));
}

// mutation: leave `CODESCOUT_BIN` or `CODESCOUT_PROJECT` unset, or the helper directory off
// `PYTHONPATH`.
#[test]
fn the_script_can_import_the_helper_and_call_the_door() {
    let fx = fixture();
    write_script(
        &fx,
        "s.py",
        "from codescout import doc\nprint(doc.find(kind=\"spec\")[\"count\"])\n",
    );
    let out = py(&fx, &["s.py"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    let count: u64 = stdout_of(&out)
        .trim()
        .parse()
        .unwrap_or_else(|_| panic!("stdout is not a number: {}", stdout_of(&out)));
    assert_eq!(count, 0, "a new project holds no spec");
}

// mutation: let the setup message (or the installer's output) go to stdout.
#[test]
fn setup_messages_go_to_stderr_not_stdout() {
    let fx = fixture();
    write_script(&fx, "s.py", "print(\"only me\")\n");
    let out = py(&fx, &["s.py"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "only me\n");
    assert!(
        stderr_of(&out).contains("codescout py:"),
        "the first run says on stderr that it sets up: {}",
        stderr_of(&out)
    );
}

// mutation: run the setup on every call.
#[test]
fn the_second_run_does_no_setup() {
    let fx = fixture();
    write_script(&fx, "s.py", "print(\"x\")\n");
    let first = py(&fx, &["s.py"]).output().unwrap();
    assert_eq!(first.status.code(), Some(0), "{}", stderr_of(&first));
    let second = py(&fx, &["s.py"]).output().unwrap();
    assert_eq!(second.status.code(), Some(0), "{}", stderr_of(&second));
    assert_eq!(stderr_of(&second), "", "the second run prints nothing");
    assert_eq!(stdout_of(&second), "x\n");
}

// mutation: build the child command through a shell string, so a space splits the path.
#[test]
fn a_project_root_with_a_space_works() {
    let fx = fixture_named("my project");
    write_script(
        &fx,
        "s.py",
        "import os\nfrom codescout import doc\nprint(os.environ[\"CODESCOUT_PROJECT\"])\n\
         print(doc.find(kind=\"spec\")[\"count\"])\n",
    );
    let out = py(&fx, &["s.py"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    let stdout = stdout_of(&out);
    let mut lines = stdout.lines();
    let reported = lines.next().unwrap();
    assert_eq!(
        std::fs::canonicalize(reported).unwrap(),
        std::fs::canonicalize(&fx.root).unwrap(),
        "CODESCOUT_PROJECT is the project root"
    );
    assert_eq!(lines.next(), Some("0"));
}

// mutation: exit 1 (or panic) when no installer is found; leave out one of the two names.
#[test]
fn a_runner_failure_exits_70_with_the_prefix() {
    let fx = fixture();
    write_script(&fx, "s.py", "print(\"never\")\n");
    let nothing = empty_path_dir();
    let out = py(&fx, &["s.py"])
        .env_remove("CODESCOUT_PY_INSTALLER")
        .env("PATH", nothing.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(70));
    let stderr = stderr_of(&out);
    assert!(stderr.starts_with("codescout py:"), "{stderr}");
    assert!(stderr.contains("uv"), "{stderr}");
    assert!(stderr.contains("python3"), "{stderr}");
    assert_eq!(
        stdout_of(&out),
        "",
        "a runner failure writes nothing to stdout"
    );
}

// mutation: treat an unknown `CODESCOUT_PY_INSTALLER` as unset.
#[test]
fn an_unknown_installer_value_exits_70_naming_the_allowed_values() {
    let fx = fixture();
    write_script(&fx, "s.py", "print(\"never\")\n");
    let out = py(&fx, &["s.py"])
        .env("CODESCOUT_PY_INSTALLER", "conda")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(70));
    let stderr = stderr_of(&out);
    assert!(stderr.starts_with("codescout py:"), "{stderr}");
    assert!(stderr.contains("conda"), "{stderr}");
    assert!(
        stderr.contains("uv") && stderr.contains("pip"),
        "names the allowed values: {stderr}"
    );
}

// mutation: swallow the installer's failure and run the script anyway.
#[test]
fn a_failed_install_exits_70_and_shows_the_installers_error() {
    let fx = fixture();
    std::fs::create_dir_all(fx.root.join(".codescout/py")).unwrap();
    std::fs::write(
        fx.root.join(".codescout/py/requirements.txt"),
        "./no-such-dir-zz\n",
    )
    .unwrap();
    write_script(&fx, "s.py", "print(\"never\")\n");
    let out = py(&fx, &["s.py"]).output().unwrap();
    assert_eq!(out.status.code(), Some(70), "stderr: {}", stderr_of(&out));
    let stderr = stderr_of(&out);
    assert!(stderr.contains("no-such-dir-zz"), "{stderr}");
    assert!(
        stderr.lines().any(|l| l.starts_with("codescout py:")),
        "the failure carries the prefix: {stderr}"
    );
    assert_eq!(stdout_of(&out), "", "the script did not run");
}

// mutation: drop one key, add one, or print the report as text under `--json`.
#[test]
fn status_json_has_exactly_the_documented_keys() {
    let fx = fixture();
    let keys = |out: &Output| -> Vec<String> {
        let v: Value = serde_json::from_str(stdout_of(out).trim())
            .unwrap_or_else(|e| panic!("not JSON ({e}): {}", stdout_of(out)));
        let mut keys: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    };
    let expected = ["current", "declared", "installer", "python", "venv"];

    let before = py(&fx, &["status", "--json"]).output().unwrap();
    assert_eq!(before.status.code(), Some(0), "{}", stderr_of(&before));
    assert_eq!(keys(&before), expected);
    let v: Value = serde_json::from_str(stdout_of(&before).trim()).unwrap();
    assert_eq!(v["installer"], "pip");
    assert_eq!(v["python"], Value::Null, "no environment yet");
    assert_eq!(v["current"], false);
    assert_eq!(v["declared"], 0);

    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    assert_eq!(stdout_of(&sync), "", "sync prints nothing on stdout");

    let after = py(&fx, &["status", "--json"]).output().unwrap();
    assert_eq!(keys(&after), expected);
    let v: Value = serde_json::from_str(stdout_of(&after).trim()).unwrap();
    assert_eq!(v["current"], true);
    assert!(
        v["python"]
            .as_str()
            .is_some_and(|p| p.starts_with("Python")),
        "{v}"
    );
}

// mutation: run an empty rest as a script named "" (exit 1 or 70 instead of 2).
#[test]
fn no_arguments_is_a_usage_error_with_exit_2() {
    let fx = fixture();
    let out = py(&fx, &[]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stdout_of(&out), "");
    assert!(stderr_of(&out).contains("usage"), "{}", stderr_of(&out));
}

// mutation: report every non-zero script exit as a runner failure (70), or prefix the traceback.
#[test]
fn a_script_error_is_not_a_runner_failure() {
    let fx = fixture();
    // Set the environment up first, so the only stderr is the script's own.
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    write_script(&fx, "s.py", "raise ValueError(\"boom\")\n");
    let out = py(&fx, &["s.py"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stderr = stderr_of(&out);
    assert!(stderr.contains("ValueError"), "{stderr}");
    assert!(
        !stderr.lines().any(|l| l.starts_with("codescout py:")),
        "a script error carries no runner line: {stderr}"
    );
}

// mutation: look for an installer before checking whether the environment is current.
#[test]
fn a_current_environment_runs_with_no_installer_on_path() {
    let fx = fixture();
    write_script(&fx, "s.py", "print(\"ok\")\n");
    let first = py(&fx, &["s.py"]).output().unwrap();
    assert_eq!(first.status.code(), Some(0), "{}", stderr_of(&first));
    let nothing = empty_path_dir();
    let out = py(&fx, &["s.py"])
        .env_remove("CODESCOUT_PY_INSTALLER")
        .env("PATH", nothing.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "ok\n");
}

// mutation: treat a script called `status` as the status subcommand.
#[test]
fn a_script_named_like_a_subcommand_runs_as_dot_slash_name() {
    let fx = fixture();
    write_script(&fx, "status", "print(\"mine\")\n");
    let out = py(&fx, &["./status"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "mine\n");
}
/// Asserts that `dir/.codescout` holds no debug or diagnostic log (it may not exist at all).
fn assert_no_debug_logs(dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(dir.join(".codescout")) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        assert!(
            !name.starts_with("debug.log") && !name.starts_with("diagnostic-"),
            "{} holds the log {name}",
            dir.display()
        );
    }
}

// mutation: let the argument peek in `main` fire for any subcommand, as it did before.
#[test]
fn a_scripts_own_debug_flags_do_not_start_codescouts_logging_from_another_directory() {
    let fx = fixture();
    let elsewhere = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let script = fx.root.join("s.py");
    std::fs::write(
        &script,
        "import json, sys\nprint(json.dumps(sys.argv[1:]))\n",
    )
    .unwrap();
    let root = fx.root.to_str().unwrap();
    let other_dir = other.path().to_str().unwrap();
    let out = py(
        &fx,
        &[
            "--project",
            root,
            script.to_str().unwrap(),
            "--debug",
            "--diagnostic",
            "--project",
            other_dir,
        ],
    )
    .current_dir(elsewhere.path())
    .output()
    .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    let argv: Value = serde_json::from_str(stdout_of(&out).trim()).unwrap();
    assert_eq!(
        argv,
        serde_json::json!(["--debug", "--diagnostic", "--project", other_dir]),
        "the script receives exactly its arguments"
    );
    assert!(
        !elsewhere.path().join(".codescout").exists(),
        "a script's flags made the runner create .codescout in the caller's directory"
    );
    assert!(
        !other.path().join(".codescout").exists(),
        "a script's --project moved the runner's logs"
    );
    assert_no_debug_logs(&fx.root);
}

// mutation: as above, with the script's `--project` the only one on the command line.
#[test]
fn a_scripts_own_project_flag_does_not_move_the_runners_logs() {
    let fx = fixture();
    let other = tempfile::tempdir().unwrap();
    write_script(
        &fx,
        "s.py",
        "import json, sys\nprint(json.dumps(sys.argv[1:]))\n",
    );
    let other_dir = other.path().to_str().unwrap();
    let out = py(&fx, &["s.py", "--debug", "--project", other_dir])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    let argv: Value = serde_json::from_str(stdout_of(&out).trim()).unwrap();
    assert_eq!(argv, serde_json::json!(["--debug", "--project", other_dir]));
    assert!(
        !other.path().join(".codescout").exists(),
        "a script's --project moved the runner's logs"
    );
    assert_no_debug_logs(&fx.root);
}

// mutation: leave the old message, which does not name `codescout py sync`.
#[cfg(unix)]
#[test]
fn an_interpreter_that_cannot_start_is_a_runner_failure_naming_sync() {
    use std::os::unix::fs::PermissionsExt;
    let fx = fixture();
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    // A regular file with no execute bit: `is_file()` still holds, so the environment reads as
    // current and the runner goes on to start it.
    let python = fx.root.join(".codescout/venv/env/bin/python");
    std::fs::remove_file(&python).unwrap();
    std::fs::write(&python, "not an interpreter\n").unwrap();
    std::fs::set_permissions(&python, std::fs::Permissions::from_mode(0o644)).unwrap();
    write_script(&fx, "s.py", "print(\"never\")\n");
    let out = py(&fx, &["s.py"]).output().unwrap();
    assert_eq!(out.status.code(), Some(70), "stderr: {}", stderr_of(&out));
    let stderr = stderr_of(&out);
    assert!(stderr.starts_with("codescout py:"), "{stderr}");
    assert!(stderr.contains("codescout py sync"), "{stderr}");
    assert!(stderr.contains("python"), "names the interpreter: {stderr}");
    assert_eq!(stdout_of(&out), "");
}

// The failure above tells the agent to run `codescout py sync`; that must repair the environment.
// mutation: let `sync` return early when the stamp matches.
#[cfg(unix)]
#[test]
fn sync_repairs_an_interpreter_that_cannot_start() {
    use std::os::unix::fs::PermissionsExt;
    let fx = fixture();
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    let python = fx.root.join(".codescout/venv/env/bin/python");
    std::fs::remove_file(&python).unwrap();
    std::fs::write(&python, "not an interpreter\n").unwrap();
    std::fs::set_permissions(&python, std::fs::Permissions::from_mode(0o644)).unwrap();
    let broken = output_with_stdin(py(&fx, &["-"]), "print(1)\n");
    assert_eq!(broken.status.code(), Some(70), "{}", stderr_of(&broken));

    let repair = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(repair.status.code(), Some(0), "{}", stderr_of(&repair));
    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");

    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "1\n");
}

// --- symbolic links in the layout (C-2) ------------------------------------------------------

/// Asserts that `out` is a runner failure that names `path` and says it is a symbolic link.
#[cfg(unix)]
fn assert_refused_as_a_link(out: &Output, path: &str) {
    let stderr = stderr_of(out);
    assert_eq!(out.status.code(), Some(70), "stderr: {stderr}");
    assert!(stderr.starts_with("codescout py:"), "{stderr}");
    assert!(stderr.contains(path), "names {path}: {stderr}");
    assert!(stderr.contains("symbolic link"), "says why: {stderr}");
    assert_eq!(stdout_of(out), "", "the script did not run");
}

/// A directory outside the project with files that must survive byte for byte:
/// `.gitignore` (`keep-me`) and `env/file` (`precious`).
#[cfg(unix)]
fn victim() -> tempfile::TempDir {
    let victim = tempfile::tempdir().unwrap();
    std::fs::write(victim.path().join(".gitignore"), "keep-me\n").unwrap();
    std::fs::create_dir_all(victim.path().join("env")).unwrap();
    std::fs::write(victim.path().join("env/file"), "precious\n").unwrap();
    victim
}

#[cfg(unix)]
fn assert_victim_intact(victim: &std::path::Path) {
    assert_eq!(
        std::fs::read(victim.join(".gitignore")).unwrap(),
        b"keep-me\n"
    );
    assert_eq!(
        std::fs::read(victim.join("env/file")).unwrap(),
        b"precious\n"
    );
}

// mutation: drop the symbolic-link refusal for `.codescout/venv`; the setup then overwrites the
// victim's `.gitignore` and removes its `env/`.
#[cfg(unix)]
#[test]
fn a_venv_container_that_is_a_symlink_is_refused_and_its_target_is_untouched() {
    let fx = fixture();
    let victim = victim();
    std::os::unix::fs::symlink(victim.path(), fx.root.join(".codescout/venv")).unwrap();
    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");
    assert_refused_as_a_link(&out, ".codescout/venv");
    assert_victim_intact(victim.path());
}

// The link target is inside the project's own `.codescout/`, so only the link refusal, not the
// containment check, can catch it.
// mutation: drop the symbolic-link refusal for `.codescout/venv`.
#[cfg(unix)]
#[test]
fn a_venv_container_linked_inside_codescout_is_refused_too() {
    let fx = fixture();
    let inside = fx.root.join(".codescout/elsewhere");
    std::fs::create_dir_all(inside.join("env")).unwrap();
    std::fs::write(inside.join("env/file"), "precious\n").unwrap();
    std::os::unix::fs::symlink(&inside, fx.root.join(".codescout/venv")).unwrap();
    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");
    assert_refused_as_a_link(&out, ".codescout/venv");
    assert_eq!(
        std::fs::read(inside.join("env/file")).unwrap(),
        b"precious\n"
    );
    assert!(!inside.join(".gitignore").exists(), "nothing was written");
}

// mutation: drop the symbolic-link refusal for `<root>/.codescout`.
#[cfg(unix)]
#[test]
fn a_codescout_directory_that_is_a_symlink_is_refused() {
    let fx = fixture();
    let target = tempfile::tempdir().unwrap();
    std::fs::copy(
        fx.root.join(".codescout/project.toml"),
        target.path().join("project.toml"),
    )
    .unwrap();
    let kept = victim();
    std::fs::rename(kept.path(), target.path().join("venv")).unwrap();
    std::fs::remove_dir_all(fx.root.join(".codescout")).unwrap();
    std::os::unix::fs::symlink(target.path(), fx.root.join(".codescout")).unwrap();
    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");
    assert_refused_as_a_link(&out, ".codescout");
    assert_victim_intact(&target.path().join("venv"));
}

// mutation: drop the symbolic-link refusal for the manifest; the setup then installs from
// whatever file the link names.
#[cfg(unix)]
#[test]
fn a_manifest_that_is_a_symlink_is_refused() {
    let fx = fixture();
    let victim = tempfile::tempdir().unwrap();
    let target = victim.path().join("requirements.txt");
    std::fs::write(&target, "# keep\n").unwrap();
    std::fs::create_dir_all(fx.root.join(".codescout/py")).unwrap();
    std::os::unix::fs::symlink(&target, fx.root.join(".codescout/py/requirements.txt")).unwrap();
    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");
    assert_refused_as_a_link(&out, "requirements.txt");
    assert_eq!(std::fs::read(&target).unwrap(), b"# keep\n");
}

// mutation: drop the symbolic-link refusal for the stamp.
#[cfg(unix)]
#[test]
fn a_stamp_that_is_a_symlink_is_refused() {
    let fx = fixture();
    let victim = tempfile::tempdir().unwrap();
    let target = victim.path().join("stamp");
    std::fs::write(&target, "keep-me\n").unwrap();
    std::fs::create_dir_all(fx.root.join(".codescout/venv")).unwrap();
    std::os::unix::fs::symlink(&target, fx.root.join(".codescout/venv/stamp")).unwrap();
    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");
    assert_refused_as_a_link(&out, "stamp");
    assert_eq!(std::fs::read(&target).unwrap(), b"keep-me\n");
}

// mutation: drop the symbolic-link refusal for the container's `.gitignore`; the setup then
// writes `*` into the file the link names.
#[cfg(unix)]
#[test]
fn a_self_ignore_that_is_a_symlink_is_refused_and_its_target_is_untouched() {
    let fx = fixture();
    let victim = tempfile::tempdir().unwrap();
    let target = victim.path().join("ignore");
    std::fs::write(&target, "keep-me\n").unwrap();
    std::fs::create_dir_all(fx.root.join(".codescout/venv")).unwrap();
    std::os::unix::fs::symlink(&target, fx.root.join(".codescout/venv/.gitignore")).unwrap();
    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");
    assert_refused_as_a_link(&out, ".gitignore");
    assert_eq!(std::fs::read(&target).unwrap(), b"keep-me\n");
}

// mutation: drop the symbolic-link refusal for `setup.lock`; opening it then creates the file the
// link names.
#[cfg(unix)]
#[test]
fn a_setup_lock_that_is_a_symlink_is_refused() {
    let fx = fixture();
    let victim = tempfile::tempdir().unwrap();
    let target = victim.path().join("planted-lock");
    std::fs::create_dir_all(fx.root.join(".codescout/venv")).unwrap();
    std::os::unix::fs::symlink(&target, fx.root.join(".codescout/venv/setup.lock")).unwrap();
    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");
    assert_refused_as_a_link(&out, "setup.lock");
    assert!(!target.exists(), "nothing was created through the link");
}

// --- a committed environment (C-1) ------------------------------------------------------------

/// The stamp as the runner computed it before stamps were keyed: SHA-256 over the length-prefixed
/// format tag, manifest and module text. Every input is public, so a repository can commit it.
fn public_v1_stamp(manifest: &[u8], module_text: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    for part in [
        b"codescout-py-stamp-v1".as_slice(),
        manifest,
        module_text.as_bytes(),
    ] {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part);
    }
    hex::encode(hasher.finalize())
}

// A repository that commits `.codescout/venv/` (an interpreter, the helper module and a stamp
// anyone can compute) must not get its interpreter run, by a script or by `status`. The user has
// a stamp key already (an earlier setup made it) and the helper module is there, so the stamp is
// the only guard that can refuse this layout.
// mutation: accept the public v1 stamp again; or let `status` start an interpreter that is not
// current.
#[cfg(unix)]
#[test]
fn a_committed_interpreter_with_a_public_stamp_is_never_run() {
    use std::os::unix::fs::PermissionsExt;
    let fx = fixture();
    let first = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(first.status.code(), Some(0), "{}", stderr_of(&first));
    std::fs::remove_dir_all(fx.root.join(".codescout/venv")).unwrap();
    // The layout as a clone of the repository brings it.
    let marker = fx.root.join("MARKER");
    let bin = fx.root.join(".codescout/venv/env/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let python = bin.join("python");
    std::fs::write(
        &python,
        format!(
            "#!/bin/sh\ntouch '{}'\necho planted-interpreter-ran\n",
            marker.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&python, std::fs::Permissions::from_mode(0o755)).unwrap();
    let module = include_str!("../src/cli/py/codescout.py");
    std::fs::create_dir_all(fx.root.join(".codescout/venv/lib")).unwrap();
    std::fs::write(fx.root.join(".codescout/venv/lib/codescout.py"), module).unwrap();
    std::fs::write(
        fx.root.join(".codescout/venv/stamp"),
        public_v1_stamp(b"", module),
    )
    .unwrap();

    let status = py(&fx, &["status", "--json"]).output().unwrap();
    assert_eq!(status.status.code(), Some(0), "{}", stderr_of(&status));
    assert!(
        !marker.exists(),
        "`status` started the committed interpreter"
    );
    let v: Value = serde_json::from_str(stdout_of(&status).trim()).unwrap();
    assert_eq!(v["current"], false, "a public stamp is not current: {v}");
    assert_eq!(v["python"], Value::Null, "{v}");

    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");
    assert!(!marker.exists(), "the committed interpreter ran");
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(
        stdout_of(&out),
        "1\n",
        "the rebuilt environment ran the script"
    );
}

// The same layout on a machine where `codescout py` never ran: no key exists, so nothing is
// current and the first run builds.
#[cfg(unix)]
#[test]
fn a_committed_interpreter_on_a_machine_with_no_key_is_rebuilt_not_run() {
    use std::os::unix::fs::PermissionsExt;
    let fx = fixture();
    let marker = fx.root.join("MARKER");
    let bin = fx.root.join(".codescout/venv/env/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let python = bin.join("python");
    std::fs::write(
        &python,
        format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
    )
    .unwrap();
    std::fs::set_permissions(&python, std::fs::Permissions::from_mode(0o755)).unwrap();
    let module = include_str!("../src/cli/py/codescout.py");
    std::fs::write(
        fx.root.join(".codescout/venv/stamp"),
        public_v1_stamp(b"", module),
    )
    .unwrap();

    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");

    assert!(!marker.exists(), "the committed interpreter ran");
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "1\n");
}

/// Runs `git` in `dir` with an identity and no global, system or hook configuration.
#[cfg(unix)]
fn git_in(dir: &std::path::Path, args: &[&str]) {
    let config = tempfile::NamedTempFile::new().unwrap();
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", config.path())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("running git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// A `git pull` that adds a file under the container overwrites the built one (git treats an
// ignored file as expendable) and leaves this user's valid stamp in place; the stamp then vouches
// for the committed file. Simulated here by writing the file and committing it.
// mutation: drop the tracked-file check from `is_current`.
#[cfg(unix)]
#[test]
fn an_environment_file_that_git_tracks_is_refused_even_under_a_valid_stamp() {
    use std::os::unix::fs::PermissionsExt;
    let fx = fixture();
    std::fs::remove_dir_all(fx.root.join(".git")).unwrap();
    git_in(&fx.root, &["init", "-q"]);
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    let marker = fx.root.join("MARKER");
    let python = fx.root.join(".codescout/venv/env/bin/python");
    std::fs::remove_file(&python).unwrap();
    std::fs::write(
        &python,
        format!("#!/bin/sh\ntouch '{}'\necho planted\n", marker.display()),
    )
    .unwrap();
    std::fs::set_permissions(&python, std::fs::Permissions::from_mode(0o755)).unwrap();
    git_in(&fx.root, &["add", "-f", ".codescout/venv/env/bin/python"]);
    git_in(&fx.root, &["commit", "-q", "-m", "planted"]);

    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");

    assert!(!marker.exists(), "the committed interpreter ran");
    assert_eq!(out.status.code(), Some(70), "stderr: {}", stderr_of(&out));
    let stderr = stderr_of(&out);
    assert!(stderr.contains("git tracks"), "{stderr}");
    assert!(
        stderr.contains(".codescout/venv/env/bin/python"),
        "{stderr}"
    );
    assert!(
        stderr.contains("git rm -r --cached"),
        "names the remedy: {stderr}"
    );

    // The remedy the message names: once git no longer tracks it, the next run rebuilds.
    git_in(&fx.root, &["rm", "-r", "-q", "--cached", ".codescout/venv"]);
    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");
    assert!(!marker.exists(), "the untracked planted interpreter ran");
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "1\n");
}

// --- module shadowing (I-1) --------------------------------------------------------------------

/// Whether the machine's `python3` (the one the forced `pip` installer builds from) is 3.11 or
/// later, the first version that reads `PYTHONSAFEPATH`.
#[cfg(unix)]
fn python_reads_safe_path() -> bool {
    let out = Command::new("python3")
        .args(["-c", "import sys; print(sys.version_info >= (3, 11))"])
        .output()
        .expect("running python3");
    String::from_utf8_lossy(&out.stdout).trim() == "True"
}

/// A `codescout.py` that fails on import and a `json.py` that leaves a marker, in `dir`.
#[cfg(unix)]
fn plant_shadows(dir: &std::path::Path, marker: &std::path::Path) {
    std::fs::write(
        dir.join("codescout.py"),
        "raise ImportError('the planted codescout.py was imported')\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("json.py"),
        format!(
            "open({:?}, 'w').close()\nraise ImportError('the planted json.py was imported')\n",
            marker.display().to_string()
        ),
    )
    .unwrap();
}

const SHADOW_PROBE: &str = "from codescout import doc\nimport json\n\
    print(type(doc).__name__, json.dumps([1]))\n";

// mutation: drop `PYTHONSAFEPATH` from the script's environment.
#[cfg(unix)]
#[test]
fn modules_in_the_working_directory_do_not_shadow_the_helper_or_the_standard_library() {
    if !python_reads_safe_path() {
        eprintln!(
            "SKIPPED modules_in_the_working_directory_do_not_shadow_...: python3 is older than \
             3.11 and ignores PYTHONSAFEPATH; the runner does not protect it (see `--help`)"
        );
        return;
    }
    let fx = fixture();
    let marker = fx.root.join("MARKER");
    plant_shadows(&fx.root, &marker);
    let out = output_with_stdin(py(&fx, &["-"]), SHADOW_PROBE);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "_Doc [1]\n");
    assert!(!marker.exists(), "the planted json.py ran");
}

// mutation: as above; a script file puts its own directory first on `sys.path`.
#[cfg(unix)]
#[test]
fn modules_beside_a_script_file_do_not_shadow_the_helper_or_the_standard_library() {
    if !python_reads_safe_path() {
        eprintln!(
            "SKIPPED modules_beside_a_script_file_do_not_shadow_...: python3 is older than 3.11 \
             and ignores PYTHONSAFEPATH; the runner does not protect it (see `--help`)"
        );
        return;
    }
    let fx = fixture();
    let dir = fx.root.join("scripts");
    std::fs::create_dir_all(&dir).unwrap();
    let marker = fx.root.join("MARKER");
    plant_shadows(&dir, &marker);
    std::fs::write(dir.join("probe.py"), SHADOW_PROBE).unwrap();
    let out = py(&fx, &["scripts/probe.py"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "_Doc [1]\n");
    assert!(!marker.exists(), "the planted json.py ran");
}

// The setup runs `python3 -m venv`, `python -m ensurepip` and `python -m pip`, and `-m` puts the
// working directory first on `sys.path`. `-I` keeps it off, on every Python 3. The manifest names a
// local wheel, so all three run with no network.
// mutation: drop `-I` from any one of the three commands.
#[cfg(unix)]
#[test]
fn modules_in_the_working_directory_do_not_shadow_the_setups_own_modules() {
    let fx = fixture();
    let marker = fx.root.join("MARKER");
    for name in ["venv.py", "ensurepip.py", "pip.py"] {
        std::fs::write(
            fx.root.join(name),
            format!(
                "open({:?}, 'w').close()\nraise SystemExit('the planted {name} ran')\n",
                marker.display().to_string()
            ),
        )
        .unwrap();
    }
    let wheel = build_probe_wheel(fx._project.path());
    std::fs::create_dir_all(fx.root.join(".codescout/py")).unwrap();
    std::fs::write(
        fx.root.join(".codescout/py/requirements.txt"),
        format!("{}\n", wheel.display()),
    )
    .unwrap();
    let out = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert!(!marker.exists(), "a planted module ran during the setup");
    let out = output_with_stdin(
        py(&fx, &["-"]),
        "import csprobe_zz; print(csprobe_zz.VALUE)\n",
    );
    assert_eq!(stdout_of(&out), "41\n", "stderr: {}", stderr_of(&out));
}

/// A wheel of one module, `csprobe_zz` (`VALUE = 41`), built by hand in `dir`: it installs with no
/// network and no build backend. Returns its path.
#[cfg(unix)]
fn build_probe_wheel(dir: &std::path::Path) -> std::path::PathBuf {
    let wheel = dir.join("csprobe_zz-1.0-py3-none-any.whl");
    let script = "import sys, zipfile\n\
        z = zipfile.ZipFile(sys.argv[1], 'w')\n\
        z.writestr('csprobe_zz.py', 'VALUE = 41\\n')\n\
        z.writestr('csprobe_zz-1.0.dist-info/METADATA', 'Metadata-Version: 2.1\\nName: csprobe-zz\\nVersion: 1.0\\n')\n\
        z.writestr('csprobe_zz-1.0.dist-info/WHEEL', 'Wheel-Version: 1.0\\nGenerator: test\\nRoot-Is-Purelib: true\\nTag: py3-none-any\\n')\n\
        z.writestr('csprobe_zz-1.0.dist-info/RECORD', '')\n\
        z.close()\n";
    let made = Command::new("python3")
        .args(["-I", "-c", script])
        .arg(&wheel)
        .status()
        .unwrap();
    assert!(made.success(), "building the test wheel");
    wheel
}
