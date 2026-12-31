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

mod executable;
use executable::write_executable;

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

/// Opts the project's checkout in to the derived index (a committed root `.gitignore` line): a
/// `doc` read of one that has not is refused (E7e-1). Turns the fixture's empty `.git/` into a
/// repository.
fn opt_in(fx: &Fixture) {
    let root = &fx.root;
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    std::fs::remove_dir_all(root.join(".git")).unwrap();
    git(&["init", "-q"]);
    std::fs::write(root.join(".gitignore"), "/.codescout/derived.db*\n").unwrap();
    git(&["add", "-A"]);
    git(&[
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
    ]);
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
        .env_remove("ANTIGRAVITY_AGENT")
        .env_remove("ANTIGRAVITY_CONVERSATION_ID")
        .env_remove("ANTIGRAVITY_SOURCE_METADATA")
        .stdin(Stdio::null());
    for name in codescout::config::embedding_env::all_names() {
        cmd.env_remove(name);
    }
    cmd
}

/// Run `cmd` with `input` on its stdin. A child that exits without reading has refused the input,
/// so a broken pipe is a normal outcome and the caller's assertions judge the result.
fn output_with_stdin(mut cmd: Command, input: &str) -> Output {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    match child.stdin.take().unwrap().write_all(input.as_bytes()) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => {}
        Err(e) => panic!("writing the child's stdin failed: {e}"),
    }
    child.wait_with_output().unwrap()
}

/// A child that exits without reading its stdin has refused the input. The helper returns its
/// output instead of panicking on the broken pipe.
#[test]
fn output_with_stdin_returns_when_the_child_exits_without_reading() {
    // 1 MiB is far over the pipe buffer, so the write cannot finish before the child is gone.
    let input = "x".repeat(1 << 20);
    let out = output_with_stdin(Command::new("true"), &input);
    assert!(out.status.success());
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

// mutation: give the script one pipe for stderr and the caller's own stdout for stdout even when the
// caller's two streams are one pipe, so the stderr tee thread writes the lines late and apart.
#[test]
fn a_script_that_alternates_its_streams_reaches_a_shared_pipe_in_the_order_it_wrote() {
    use std::io::Read;
    let fx = fixture();
    write_script(
        &fx,
        "ordered.py",
        "import sys\nfor i in range(300):\n    print(f'out{i}', flush=True)\n    \
         print(f'err{i}', file=sys.stderr, flush=True)\n",
    );
    // The caller's stdout and stderr are one pipe: `codescout py ordered.py 2>&1`.
    let (mut reader, writer) = std::io::pipe().unwrap();
    let mut cmd = py(&fx, &["ordered.py"]);
    cmd.stdout(writer.try_clone().unwrap()).stderr(writer);
    let mut child = cmd.spawn().unwrap();
    // The command holds the write end: without this the read below never sees the end.
    drop(cmd);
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
    opt_in(&fx);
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
        container(&fx).join("stamp").is_file(),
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
    opt_in(&fx);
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
    opt_in(&fx);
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
// --- a manifest cannot include files (m-a, m-new-1) --------------------------------------------

/// Writes `text` as the fixture's manifest, and `extra.txt` beside it (the file its include lines
/// name) with a line that would install.
fn write_including_manifest(fx: &Fixture, text: &str) -> std::path::PathBuf {
    let dir = fx.root.join(".codescout/py");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("extra.txt"), "six\n").unwrap();
    let manifest = dir.join("requirements.txt");
    std::fs::write(&manifest, text).unwrap();
    manifest
}

/// The refusal of `-r extra.txt` on line 2: exit 70, the line named by number and text, the rule
/// and the remedy, nothing on stdout and no setup started.
fn assert_refused_include(out: &Output, what: &str) {
    let stderr = stderr_of(out);
    assert_eq!(out.status.code(), Some(70), "{what}: {stderr}");
    assert!(stderr.starts_with("codescout py:"), "{what}: {stderr}");
    assert!(
        stderr.contains("line 2: `-r extra.txt`"),
        "{what}: {stderr}"
    );
    assert!(stderr.contains("cannot include files"), "{what}: {stderr}");
    assert!(
        stderr.contains("`.codescout/py/requirements.txt` itself"),
        "{what}: names the remedy: {stderr}"
    );
    assert!(
        !stderr.contains("setting up") && !stderr.contains("building"),
        "{what}: refused before any setup: {stderr}"
    );
    assert_eq!(stdout_of(out), "", "{what}: nothing ran");
}

// mutation: refuse the include only when the setup reads the manifest (after the setup line and
// after the container is made); check `run` only; accept the line.
#[test]
fn a_manifest_that_includes_a_file_is_refused_by_run_add_and_sync() {
    let text = "rich\n-r extra.txt\n";
    for (what, args) in [
        ("run", &["-"][..]),
        ("add", &["add", "zz-pkg"][..]),
        ("sync", &["sync"][..]),
    ] {
        let fx = fixture();
        let manifest = write_including_manifest(&fx, text);
        let out = output_with_stdin(py(&fx, args), "print(\"ran\")\n");
        assert_refused_include(&out, what);
        assert_eq!(std::fs::read_to_string(&manifest).unwrap(), text, "{what}");
        assert!(
            !container(&fx).exists(),
            "{what}: nothing is made for a refused manifest"
        );
    }
}

// An include line added to the manifest of a built environment: the environment is not current,
// and `status` says why the next run fails, as for its other refusals, and exits 0.
// mutation: leave the manifest out of the refusal `status` reports.
#[test]
fn status_reports_a_manifest_that_includes_a_file_as_refused() {
    let fx = fixture();
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    write_including_manifest(&fx, "rich\n-r extra.txt\n");

    let text = py(&fx, &["status"]).output().unwrap();
    let json = py(&fx, &["status", "--json"]).output().unwrap();

    assert_eq!(text.status.code(), Some(0), "{}", stderr_of(&text));
    assert_eq!(json.status.code(), Some(0), "{}", stderr_of(&json));
    let text = stdout_of(&text);
    assert!(text.contains("current:   no"), "{text}");
    assert!(text.contains("cannot be used"), "{text}");
    assert!(text.contains("line 2: `-r extra.txt`"), "{text}");
    assert!(!text.contains("the next script run"), "{text}");
    let v: Value = serde_json::from_str(stdout_of(&json).trim()).unwrap();
    assert_eq!(v["current"], false, "{v}");
    assert_eq!(v["declared"], 2, "the lines are still counted: {v}");
    assert!(
        v["refused"]
            .as_str()
            .is_some_and(|reason| reason.contains("cannot include files")),
        "{v}"
    );
}

// The whole path: a manifest that includes the file listing a package is refused, and once that
// line is in the manifest itself the package installs and the script imports it.
// mutation: accept the include line (pip installs the included wheel and the first run passes).
#[test]
fn a_package_an_included_file_names_installs_once_its_line_is_in_the_manifest() {
    let fx = fixture();
    let wheel = build_probe_wheel(fx._project.path());
    let manifest = write_including_manifest(&fx, "# packages\n-r extra.txt\n");
    std::fs::write(
        manifest.with_file_name("extra.txt"),
        format!("{}\n", wheel.display()),
    )
    .unwrap();
    let script = "import csprobe_zz; print(csprobe_zz.VALUE)\n";

    let refused = output_with_stdin(py(&fx, &["-"]), script);
    std::fs::write(&manifest, format!("# packages\n{}\n", wheel.display())).unwrap();
    let ran = output_with_stdin(py(&fx, &["-"]), script);

    assert_refused_include(&refused, "the include");
    assert_eq!(ran.status.code(), Some(0), "{}", stderr_of(&ran));
    assert_eq!(stdout_of(&ran), "41\n");
}
// --- signals sent to the runner (M-8) --------------------------------------------------------

/// A process a test started, killed when the guard drops if it still runs: a script or an
/// installer the runner failed to stop must not outlive the test.
struct Reap(i32);

impl Drop for Reap {
    fn drop(&mut self) {
        if alive(self.0) {
            // SAFETY: `kill` takes plain integers; the pid is one this test started.
            unsafe {
                libc::kill(self.0, libc::SIGKILL);
            }
        }
    }
}

/// Whether a process with this pid exists (a zombie counts).
fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 checks for the process and sends nothing.
    unsafe { libc::kill(pid, 0) == 0 }
}

fn send(pid: u32, signal: i32) {
    // SAFETY: `kill` takes plain integers; the pid is the runner this test started.
    assert_eq!(
        unsafe { libc::kill(pid as i32, signal) },
        0,
        "kill {signal}"
    );
}

/// `cmd` with SIGINT, SIGTERM and SIGHUP at their defaults in the child, then each of `ignored`
/// ignored: a test runner can inherit SIGINT ignored (a shell starts a background job so) or
/// SIGHUP ignored (`nohup`), and the runner leaves a signal it was started ignoring ignored.
fn with_signals(mut cmd: Command, ignored: &'static [i32]) -> Command {
    use std::os::unix::process::CommandExt;
    // SAFETY: `signal` is async-signal-safe and changes only the child's own dispositions.
    unsafe {
        cmd.pre_exec(move || {
            for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
                libc::signal(signal, libc::SIG_DFL);
            }
            for signal in ignored {
                libc::signal(*signal, libc::SIG_IGN);
            }
            Ok(())
        });
    }
    cmd
}

/// The pid that the process under test writes to `path`, waited for up to 30 s (a first setup
/// runs before the script).
fn wait_for_pid(path: &std::path::Path) -> i32 {
    let start = std::time::Instant::now();
    loop {
        if let Ok(text) = std::fs::read_to_string(path) {
            if let Ok(pid) = text.trim().parse() {
                return pid;
            }
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(30),
            "no pid in {}",
            path.display()
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Waits for `path` to exist, up to 10 s.
fn wait_for_file(path: &std::path::Path) {
    let start = std::time::Instant::now();
    while !path.exists() {
        assert!(
            start.elapsed() < std::time::Duration::from_secs(10),
            "{} did not appear",
            path.display()
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Waits until the runner `pid` has told its signal forwarding the script's pid and sits in
/// `waitid` (the wait of `signals.rs`), up to 10 s. The script writes its pid file a few
/// milliseconds after it starts, which can be before a runner that a busy machine preempted right
/// after the spawn has set the child: a kernel-sent SIGINT that reaches such a runner is kept
/// pending and sent to a script that already got the group's copy, so the script sees two. A
/// terminal's Ctrl-C comes seconds after the start, so a test that sends one waits for this
/// first. Where `/proc/<pid>/syscall` cannot be read it returns at once, and the test goes
/// on without the wait.
#[cfg(target_os = "linux")]
fn wait_until_runner_waits(pid: u32) {
    if std::fs::read_to_string(format!("/proc/{pid}/syscall")).is_err() {
        return;
    }
    // `SYS_waitid` is a `c_long`: `i64` here, narrower on 32-bit targets, so the cast stays.
    #[allow(clippy::unnecessary_cast)]
    let in_waitid = |task: std::fs::DirEntry| {
        std::fs::read_to_string(task.path().join("syscall"))
            .ok()
            .and_then(|text| text.split_whitespace().next()?.parse::<i64>().ok())
            == Some(libc::SYS_waitid as i64)
    };
    let start = std::time::Instant::now();
    loop {
        let waiting = std::fs::read_dir(format!("/proc/{pid}/task"))
            .into_iter()
            .flatten()
            .flatten()
            .any(in_waitid);
        if waiting {
            return;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(10),
            "the runner {pid} never waited for its script"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// The exit of `child`, waited for up to 10 s; `None` when it still runs (it is then killed).
fn wait_bounded(child: &mut std::process::Child) -> Option<std::process::ExitStatus> {
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(10) {
        if let Some(status) = child.try_wait().unwrap() {
            return Some(status);
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

/// A script that writes its pid to the file `argv[1]` names, then sleeps; `PRELUDE` runs first.
fn sleeper(prelude: &str) -> String {
    format!(
        "import os, signal, sys, time\n{prelude}\n\
         with open(sys.argv[1] + '.tmp', 'w') as f:\n    f.write(str(os.getpid()))\n\
         os.replace(sys.argv[1] + '.tmp', sys.argv[1])\ntime.sleep(30)\n"
    )
}

/// The runner on `script` in a built environment, started with `ignored` signals ignored, its
/// stderr in a file. Returns the runner, the script's pid and the stderr file.
fn start_sleeper(
    fx: &Fixture,
    script: &str,
    ignored: &'static [i32],
) -> (std::process::Child, Reap, std::path::PathBuf) {
    let sync = py(fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    write_script(fx, "sleeper.py", script);
    let pid_file = fx.state.path().join("script.pid");
    let stderr = fx.state.path().join("runner.stderr");
    let runner = with_signals(py(fx, &["sleeper.py", pid_file.to_str().unwrap()]), ignored)
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&stderr).unwrap())
        .spawn()
        .unwrap();
    let script = Reap(wait_for_pid(&pid_file));
    (runner, script, stderr)
}

// M-8: SIGINT, SIGTERM or SIGHUP sent to the runner alone reaches the script, and the runner
// exits as the script did, `128 + signal`, saying so on stderr. Before, the runner died and the
// script ran on.
// mutation: drop the forwarding; exit 0 (or 70) instead of `128 + signal`; drop the stderr line.
#[test]
fn a_signal_sent_to_the_runner_alone_stops_the_script_and_the_runner_exits_128_plus_it() {
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        let fx = fixture();
        let (mut runner, script, stderr) = start_sleeper(&fx, &sleeper(""), &[]);

        send(runner.id(), signal);
        let status = wait_bounded(&mut runner);

        let stderr = std::fs::read_to_string(&stderr).unwrap();
        assert_eq!(
            status.and_then(|s| s.code()),
            Some(128 + signal),
            "signal {signal}: {status:?}: {stderr}"
        );
        assert!(!alive(script.0), "signal {signal}: the script still runs");
        assert!(
            stderr
                .lines()
                .any(|line| line == format!("codescout py: stopped by signal {signal}")),
            "signal {signal}: {stderr}"
        );
    }
}

// A script that handles the signal decides how it ends: the runner waits for it and exits with
// its code, and says nothing about a signal.
// mutation: end the runner on the first signal instead of waiting for the script.
#[test]
fn a_script_that_handles_sigterm_and_exits_3_gives_the_runner_exit_3() {
    let fx = fixture();
    let prelude =
        "def stop(*_):\n    time.sleep(0.3)\n    sys.exit(3)\nsignal.signal(signal.SIGTERM, stop)";
    let (mut runner, script, stderr) = start_sleeper(&fx, &sleeper(prelude), &[]);

    send(runner.id(), libc::SIGTERM);
    let status = wait_bounded(&mut runner);

    let stderr = std::fs::read_to_string(&stderr).unwrap();
    assert_eq!(
        status.and_then(|s| s.code()),
        Some(3),
        "{status:?}: {stderr}"
    );
    assert!(!alive(script.0));
    assert!(!stderr.contains("stopped by signal"), "{stderr}");
}

// A second signal while the runner waits is forwarded again, and the runner is still there to
// forward it.
// mutation: forward the first signal only; let the second end the runner (a handler that resets).
#[test]
fn a_second_signal_is_forwarded_again_and_does_not_end_the_runner_first() {
    let fx = fixture();
    let first = fx.state.path().join("first-signal");
    let prelude = format!(
        "def stop(*_):\n    if not os.path.exists({first:?}):\n        open({first:?}, 'w').close()\n        return\n    signal.signal(signal.SIGTERM, signal.SIG_DFL)\n    os.kill(os.getpid(), signal.SIGTERM)\nsignal.signal(signal.SIGTERM, stop)",
        first = first.display().to_string()
    );
    let (mut runner, script, stderr) = start_sleeper(&fx, &sleeper(&prelude), &[]);

    send(runner.id(), libc::SIGTERM);
    wait_for_file(&first);
    assert!(runner.try_wait().unwrap().is_none(), "the runner waits on");
    send(runner.id(), libc::SIGTERM);
    let status = wait_bounded(&mut runner);

    let stderr = std::fs::read_to_string(&stderr).unwrap();
    assert_eq!(
        status.and_then(|s| s.code()),
        Some(143),
        "{status:?}: {stderr}"
    );
    assert!(!alive(script.0));
}

// `nohup codescout py ...`: a signal the runner was started ignoring stays ignored, for the
// runner and for the script, as a shell leaves it.
// mutation: forward every one of the three signals whatever its disposition at start.
#[test]
fn a_signal_the_runner_was_started_ignoring_stays_ignored() {
    let fx = fixture();
    let (mut runner, script, _stderr) = start_sleeper(&fx, &sleeper(""), &[libc::SIGHUP]);

    send(runner.id(), libc::SIGHUP);
    std::thread::sleep(std::time::Duration::from_millis(300));
    let after_hup = runner.try_wait().unwrap();
    let script_after_hup = alive(script.0);
    send(runner.id(), libc::SIGTERM);
    let status = wait_bounded(&mut runner);

    assert_eq!(after_hup, None, "SIGHUP ended the runner");
    assert!(script_after_hup, "SIGHUP reached the script");
    assert_eq!(status.and_then(|s| s.code()), Some(143), "{status:?}");
    assert!(!alive(script.0));
}
/// `cmd` started as the leader of a new session whose controlling terminal is a new pty, with the
/// pty as its stdin. Returns the master side: writing `\x03` to it makes the kernel send SIGINT
/// to the terminal's foreground process group, the runner and its script, as a terminal's
/// Ctrl-C does.
#[cfg(target_os = "linux")]
fn on_a_terminal(mut cmd: Command) -> (Command, std::fs::File) {
    use std::os::fd::FromRawFd;
    use std::os::unix::process::CommandExt;
    // SAFETY: plain libc calls on a descriptor this test owns; the slave name is a C string the
    // kernel wrote into `name`.
    let (master, slave) = unsafe {
        let master = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
        assert!(master >= 0, "posix_openpt");
        // Not inherited: the master must close when the test drops it, which hangs the
        // terminal up.
        assert_eq!(
            libc::fcntl(master, libc::F_SETFD, libc::FD_CLOEXEC),
            0,
            "FD_CLOEXEC"
        );
        assert_eq!(libc::grantpt(master), 0, "grantpt");
        assert_eq!(libc::unlockpt(master), 0, "unlockpt");
        let mut name = [0 as libc::c_char; 128];
        assert_eq!(
            libc::ptsname_r(master, name.as_mut_ptr(), name.len()),
            0,
            "ptsname_r"
        );
        (
            std::fs::File::from_raw_fd(master),
            std::ffi::CStr::from_ptr(name.as_ptr()).to_owned(),
        )
    };
    // SAFETY: `setsid`, `open`, `ioctl` and `dup2` are async-signal-safe and act on the child only.
    unsafe {
        cmd.pre_exec(move || {
            if libc::setsid() < 0 {
                return Err(std::io::Error::last_os_error());
            }
            let fd = libc::open(slave.as_ptr(), libc::O_RDWR);
            if fd < 0 || libc::ioctl(fd, libc::TIOCSCTTY, 0) < 0 || libc::dup2(fd, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    (cmd, master)
}

// F2 (re-review I-2): a terminal's Ctrl-C reaches the script once. The kernel sends it to the
// whole foreground group, the script included, so the runner must not send the script a second
// one. It still knows it was stopped: a script the Ctrl-C ends gives 130 and the stderr line.
// Ten trials: before the fix 6 of 8 saw two (the second can merge into the first while it is
// pending, so one trial alone proves little).
// mutation: forward a signal whatever sent it.
#[cfg(target_os = "linux")]
#[test]
fn a_terminal_ctrl_c_reaches_the_script_once() {
    let fx = fixture();
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    let count_file = fx.state.path().join("count");
    let counting = format!(
        "count = []\ndef seen(*_):\n    count.append(1)\nsignal.signal(signal.SIGINT, seen)\n\
         import threading\ndef report():\n    while not count:\n        time.sleep(0.01)\n    \
         time.sleep(0.4)\n    open({count:?}, 'w').write(str(len(count)))\n    os._exit(0)\n\
         threading.Thread(target=report, daemon=True).start()",
        count = count_file.display().to_string()
    );
    write_script(&fx, "counting.py", &sleeper(&counting));
    write_script(&fx, "plain.py", &sleeper(""));
    let pid_file = fx.state.path().join("script.pid");
    let stderr = fx.state.path().join("runner.stderr");
    let run = |script: &str| {
        let _ = std::fs::remove_file(&pid_file);
        let _ = std::fs::remove_file(&count_file);
        let (cmd, master) = on_a_terminal(with_signals(
            py(&fx, &[script, pid_file.to_str().unwrap()]),
            &[],
        ));
        let mut cmd = cmd;
        let runner = cmd
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&stderr).unwrap())
            .spawn()
            .unwrap();
        let script = Reap(wait_for_pid(&pid_file));
        wait_until_runner_waits(runner.id());
        (runner, script, master)
    };

    let mut counts = Vec::new();
    for _ in 0..10 {
        let (mut runner, script, mut master) = run("counting.py");
        master.write_all(b"\x03").unwrap();
        let status = wait_bounded(&mut runner);
        assert_eq!(status.and_then(|s| s.code()), Some(0), "{status:?}");
        assert!(!alive(script.0));
        counts.push(std::fs::read_to_string(&count_file).unwrap());
    }
    let (mut runner, script, mut master) = run("plain.py");
    master.write_all(b"\x03").unwrap();
    let status = wait_bounded(&mut runner);
    let stderr = std::fs::read_to_string(&stderr).unwrap();

    assert!(
        counts.iter().all(|c| c == "1"),
        "SIGINTs the script saw: {counts:?}"
    );
    assert_eq!(
        status.and_then(|s| s.code()),
        Some(130),
        "{status:?}: {stderr}"
    );
    assert!(!alive(script.0));
    assert!(
        stderr
            .lines()
            .any(|l| l == "codescout py: stopped by signal 2"),
        "{stderr}"
    );
}

// A SIGINT that reaches the runner after its script handled an earlier one and ended must not kill
// the runner. A `killpg` from a process reaches the runner twice: once with the group, once sent on by
// the box that ran it. The second copy can land while the runner still reads the tail of the script's
// streams, and a runner whose dispositions are back to default dies of it: 130 in place of the
// script's own exit code.
// mutation: put the dispositions back as soon as the script ended (`Watch::wait` dropping its handlers
// before the tail of the streams is read).
#[cfg(target_os = "linux")]
#[test]
fn a_sigint_after_the_script_ended_does_not_change_its_exit_code() {
    use std::io::{BufRead, BufReader};
    let fx = fixture();
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    // The script leaves a child that holds its stderr open, so the runner reads that stream for two
    // grace periods (600 ms) after the script has ended.
    write_script(
        &fx,
        "late.py",
        "import os, signal, subprocess, time\n\
         subprocess.Popen(['sleep', '3'], stdout=subprocess.DEVNULL)\n\
         def stop(*_):\n    print('cleanup-line', flush=True)\n    os._exit(3)\n\
         signal.signal(signal.SIGINT, stop)\nprint('started', flush=True)\ntime.sleep(20)\n",
    );
    let mut runner = py(&fx, &["late.py"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = runner.id();
    let mut out = BufReader::new(runner.stdout.take().unwrap());
    let mut line = String::new();
    out.read_line(&mut line).unwrap();
    assert_eq!(line, "started\n", "the script did not start");
    let interrupt = || {
        let sent = Command::new("sh")
            .arg("-c")
            .arg(format!("kill -s INT {pid}"))
            .status()
            .unwrap();
        assert!(sent.success(), "the signal was not sent");
    };
    interrupt();
    line.clear();
    out.read_line(&mut line).unwrap();
    assert_eq!(
        line, "cleanup-line\n",
        "the script did not handle the signal"
    );
    // The script has ended and the runner reads what is left of its stderr.
    std::thread::sleep(std::time::Duration::from_millis(100));
    interrupt();
    let status = wait_bounded(&mut runner);
    assert_eq!(
        status.and_then(|s| s.code()),
        Some(3),
        "the script's own exit code passes through: {status:?}"
    );
}

// W2-1 (re-review 2 I-1): when the runner leads its session (`sh -c` and `bash -c` exec one
// command, so `ssh -t host codescout py x.py` gives this shape), a hangup's SIGHUP goes from the
// kernel to the session leader alone. The runner must send it on, or the script runs on after the
// terminal is gone. `on_a_terminal` makes the runner the leader of a session whose controlling
// terminal is the pty; closing the master hangs that terminal up. The second trial has the
// runner's stderr on that terminal too, as under `ssh -t`: the stopped line then cannot be
// written, and the runner must still exit 129, not panic.
// mutation: never forward a kernel-sent signal, whether or not the runner leads its session;
// print the stopped line with `eprintln!` (which panics on a hung-up terminal: exit 101).
#[cfg(target_os = "linux")]
#[test]
fn a_hangup_reaches_the_script_when_the_runner_leads_its_session() {
    use std::os::unix::process::CommandExt;
    let fx = fixture();
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    write_script(&fx, "plain.py", &sleeper(""));
    let pid_file = fx.state.path().join("script.pid");
    let stderr = fx.state.path().join("runner.stderr");
    for stderr_on_the_terminal in [false, true] {
        let _ = std::fs::remove_file(&pid_file);
        let (mut cmd, master) = on_a_terminal(with_signals(
            py(&fx, &["plain.py", pid_file.to_str().unwrap()]),
            &[],
        ));
        cmd.stdout(Stdio::null())
            .stderr(std::fs::File::create(&stderr).unwrap());
        if stderr_on_the_terminal {
            // SAFETY: `dup2` is async-signal-safe; fd 0 is the terminal (`on_a_terminal`).
            unsafe {
                cmd.pre_exec(|| {
                    if libc::dup2(0, 2) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
        }
        let mut runner = cmd.spawn().unwrap();
        let script = Reap(wait_for_pid(&pid_file));

        drop(master);
        let status = wait_bounded(&mut runner);

        let stderr = std::fs::read_to_string(&stderr).unwrap();
        let what = if stderr_on_the_terminal {
            "stderr on the terminal"
        } else {
            "stderr in a file"
        };
        assert_eq!(
            status.and_then(|s| s.code()),
            Some(129),
            "{what}: {status:?}: {stderr}"
        );
        assert!(
            !alive(script.0),
            "{what}: the script runs on after the hangup"
        );
        if !stderr_on_the_terminal {
            assert!(
                stderr
                    .lines()
                    .any(|l| l == "codescout py: stopped by signal 1"),
                "{stderr}"
            );
        }
    }
}
/// `cmd` (the runner) run as a child of `sh`, in the shell's process group: the shell, not the
/// runner, leads the session that `on_a_terminal` makes.
#[cfg(target_os = "linux")]
fn under_a_shell(cmd: &Command) -> Command {
    let mut shell = Command::new("sh");
    shell
        .args(["-c", "\"$0\" \"$@\"; :"])
        .arg(cmd.get_program())
        .args(cmd.get_args());
    if let Some(dir) = cmd.get_current_dir() {
        shell.current_dir(dir);
    }
    for (name, value) in cmd.get_envs() {
        match value {
            Some(value) => shell.env(name, value),
            None => shell.env_remove(name),
        };
    }
    shell
}

// W2-1, the other half: when the session leader exits, the kernel sends SIGHUP to the
// terminal's foreground process group, the runner and its script both. A runner that does not
// lead its session must not send the script a second one.
// mutation: send a kernel-sent SIGHUP on whether or not the runner leads its session.
#[cfg(target_os = "linux")]
#[test]
fn the_hangup_the_kernel_sends_the_group_reaches_the_script_once() {
    let fx = fixture();
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    let count_file = fx.state.path().join("count");
    // Each delivery writes one byte to the wakeup fd, even when Python runs its handler once for
    // two deliveries.
    let counting = format!(
        "wake_r, wake_w = os.pipe()\nos.set_blocking(wake_w, False)\nsignal.set_wakeup_fd(wake_w)\n\
         signal.signal(signal.SIGHUP, lambda *_: None)\n\
         import threading\ndef report():\n    seen = os.read(wake_r, 64)\n    time.sleep(0.4)\n    \
         os.set_blocking(wake_r, False)\n    try:\n        seen += os.read(wake_r, 64)\n    \
         except BlockingIOError:\n        pass\n    \
         open({count:?}, 'w').write(str(seen.count(bytes([signal.SIGHUP]))))\n    os._exit(0)\n\
         threading.Thread(target=report, daemon=True).start()",
        count = count_file.display().to_string()
    );
    write_script(&fx, "counting.py", &sleeper(&counting));
    let pid_file = fx.state.path().join("script.pid");
    let mut counts = Vec::new();
    for _ in 0..6 {
        let _ = std::fs::remove_file(&pid_file);
        let _ = std::fs::remove_file(&count_file);
        let runner = py(&fx, &["counting.py", pid_file.to_str().unwrap()]);
        let (mut cmd, _master) = on_a_terminal(with_signals(under_a_shell(&runner), &[]));
        let mut leader = cmd
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let script = Reap(wait_for_pid(&pid_file));

        leader.kill().unwrap();
        leader.wait().unwrap();
        wait_for_file(&count_file);
        std::thread::sleep(std::time::Duration::from_millis(100));
        counts.push(std::fs::read_to_string(&count_file).unwrap());
        drop(script);
    }
    assert!(
        counts.iter().all(|c| c == "1"),
        "SIGHUPs the script saw: {counts:?}"
    );
}

/// A fake `uv` that writes its pid to `pid_file` and sleeps: an installer step that runs long.
fn sleeping_uv(pid_file: &std::path::Path) -> tempfile::TempDir {
    let bin = tempfile::tempdir().unwrap();
    let uv = bin.path().join("uv");
    std::fs::write(
        &uv,
        format!(
            "#!/bin/sh\necho $$ > '{pid}.tmp' && mv '{pid}.tmp' '{pid}'\nexec sleep 30\n",
            pid = pid_file.display()
        ),
    )
    .unwrap();
    set_mode(&uv, 0o755);
    bin
}

// M-8: an installer child is stopped with the runner. The setup leaves no stamp, its lock is
// released, and the next run builds the environment. Checked for `sync`, a first run, and `add`.
// mutation: drop the forwarding (the installer outlives the runner); keep going with the setup
// after a stopped step; exit 70 instead of `128 + signal`.
#[test]
fn an_installer_stopped_by_a_signal_to_the_runner_leaves_no_stamp_and_no_process() {
    for what in ["sync", "first run", "add"] {
        let fx = fixture();
        if what == "add" {
            let sync = py(&fx, &["sync"]).output().unwrap();
            assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
            assert!(container(&fx).join("stamp").is_file());
        }
        let pid_file = fx.state.path().join("uv.pid");
        let bin = sleeping_uv(&pid_file);
        let mut path = vec![bin.path().to_path_buf()];
        path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
        let args: &[&str] = match what {
            "sync" => &["sync"],
            "first run" => &["-"],
            _ => &["add", "zz-pkg"],
        };
        let stderr = fx.state.path().join("runner.stderr");
        let mut cmd = with_signals(py(&fx, args), &[]);
        cmd.env("CODESCOUT_PY_INSTALLER", "uv")
            .env("PATH", std::env::join_paths(path).unwrap())
            .stdout(Stdio::piped())
            .stderr(std::fs::File::create(&stderr).unwrap());
        let mut runner = cmd.spawn().unwrap();
        let installer = Reap(wait_for_pid(&pid_file));

        send(runner.id(), libc::SIGTERM);
        let status = wait_bounded(&mut runner);

        let stderr = std::fs::read_to_string(&stderr).unwrap();
        assert_eq!(
            status.and_then(|s| s.code()),
            Some(143),
            "{what}: {status:?}: {stderr}"
        );
        assert!(!alive(installer.0), "{what}: the installer still runs");
        assert!(
            stderr.contains("codescout py: stopped by signal 15"),
            "{what}: {stderr}"
        );
        assert!(
            !container(&fx).join("stamp").exists(),
            "{what}: a stopped setup leaves no stamp"
        );
        let mut stdout = String::new();
        std::io::Read::read_to_string(&mut runner.stdout.take().unwrap(), &mut stdout).unwrap();
        assert_eq!(stdout, "", "{what}: no script ran");
        if what == "add" {
            let manifest = fx.root.join(".codescout/py/requirements.txt");
            assert!(
                !std::fs::read_to_string(manifest)
                    .unwrap_or_default()
                    .contains("zz-pkg"),
                "{what}: the manifest is unchanged"
            );
        }
        let next = output_with_stdin(py(&fx, &["-"]), "print(\"ran\")\n");
        assert_eq!(next.status.code(), Some(0), "{what}: {}", stderr_of(&next));
        assert_eq!(
            stdout_of(&next),
            "ran\n",
            "{what}: the next run builds and runs"
        );
    }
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
    assert_eq!(v["venv"], container(&fx).display().to_string().as_str());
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
    let python = container(&fx).join("env/bin/python");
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
    let python = container(&fx).join("env/bin/python");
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

// --- where the environment lives (R-1) --------------------------------------------------------

/// The container that holds this fixture's environment: `<state dir>/codescout/venvs/<project
/// key>`. The key is the first 16 hex characters of SHA-256 over the canonical project root, and
/// the state directory is the fixture's (`XDG_STATE_HOME`).
fn container(fx: &Fixture) -> std::path::PathBuf {
    container_under(fx.state.path(), &fx.root)
}

/// The container of the project at `root` under the state directory `state`, resolved as the
/// runner resolves it (when it exists).
fn container_under(state: &std::path::Path, root: &std::path::Path) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    let canonical = std::fs::canonicalize(root).unwrap();
    let digest = Sha256::digest(canonical.as_os_str().as_encoded_bytes());
    std::fs::canonicalize(state)
        .unwrap_or_else(|_| state.to_path_buf())
        .join("codescout")
        .join("venvs")
        .join(&hex::encode(digest)[..16])
}

/// The permission bits of `path` itself (a link is not followed).
fn mode_of(path: &std::path::Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::symlink_metadata(path)
        .unwrap()
        .permissions()
        .mode()
        & 0o777
}

fn set_mode(path: &std::path::Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// `<state>/codescout` (0700 when the setup makes it; the MCP server may make it first, with the
/// user's umask), `<state>/codescout/venvs` and the container (always 0700).
fn private_chain(fx: &Fixture) -> [std::path::PathBuf; 3] {
    let container = container(fx);
    let venvs = container.parent().unwrap().to_path_buf();
    let codescout = venvs.parent().unwrap().to_path_buf();
    [codescout, venvs, container]
}

// mutation: keep the environment under `<root>/.codescout/venv/`.
#[test]
fn the_environment_lives_in_the_state_directory_and_nothing_lands_in_the_checkout() {
    let fx = fixture();
    let out = output_with_stdin(py(&fx, &["-"]), "import sys\nprint(sys.prefix)\n");
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    let container = container(&fx);
    assert_eq!(
        std::fs::canonicalize(stdout_of(&out).trim()).unwrap(),
        std::fs::canonicalize(container.join("env")).unwrap(),
        "the script ran in the container's environment"
    );
    assert!(container.join("stamp").is_file());
    assert!(container.join("lib/codescout.py").is_file());
    assert!(container.join("setup.lock").is_file());
    assert!(
        !fx.root.join(".codescout/venv").exists(),
        "the setup wrote nothing under the checkout's .codescout"
    );
    assert_eq!(
        std::fs::read_dir(fx.root.join(".codescout"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>(),
        vec!["project.toml".to_string()],
        "only what the fixture put there"
    );
}

// mutation: compute the key from the path as given (a link or a subdirectory), not from the
// canonical project root.
#[test]
fn every_spelling_of_the_project_names_one_container() {
    let fx = fixture();
    let deep = fx.root.join("src/deep");
    std::fs::create_dir_all(&deep).unwrap();
    let holder = tempfile::tempdir().unwrap();
    let via = holder.path().join("via");
    std::os::unix::fs::symlink(&fx.root, &via).unwrap();
    let expected = container(&fx).display().to_string();
    for start in [fx.root.clone(), deep, via.clone(), via.join("src/deep")] {
        let out = py(
            &fx,
            &["--project", start.to_str().unwrap(), "status", "--json"],
        )
        .output()
        .unwrap();
        assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
        let v: Value = serde_json::from_str(stdout_of(&out).trim()).unwrap();
        assert_eq!(v["venv"], expected.as_str(), "from {}", start.display());
    }
}

// mutation: make the state directories with the default mode (umask 022 gives 0755).
#[test]
fn the_state_directories_are_created_private() {
    let fx = fixture();
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    for dir in private_chain(&fx) {
        assert_eq!(mode_of(&dir), 0o700, "{}", dir.display());
    }
}

// mutation: drop the private-directory check on `venvs` or the container, in the currency check
// or in the setup. (`<state>/codescout` is shared with the MCP server and checked for less:
// `under_umask_002_a_codescout_directory_the_server_made_first_is_used`.)
#[test]
fn a_directory_in_the_chain_that_others_can_write_is_refused() {
    for level in 1..3 {
        let fx = fixture();
        let sync = py(&fx, &["sync"]).output().unwrap();
        assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
        let dir = private_chain(&fx)[level].clone();
        set_mode(&dir, 0o770);

        let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");
        let status = py(&fx, &["status", "--json"]).output().unwrap();
        set_mode(&dir, 0o700);

        let stderr = stderr_of(&out);
        assert_eq!(out.status.code(), Some(70), "{}: {stderr}", dir.display());
        assert!(stderr.starts_with("codescout py:"), "{stderr}");
        assert!(stderr.contains(&dir.display().to_string()), "{stderr}");
        assert!(stderr.contains("writable by group or other"), "{stderr}");
        assert_eq!(stdout_of(&out), "", "the script did not run");
        let v: Value = serde_json::from_str(stdout_of(&status).trim()).unwrap();
        assert_eq!(v["current"], false, "{}: {v}", dir.display());
    }
}

/// `cmd` run under the file mode creation mask `mask`, set in the child only.
fn with_umask(mut cmd: Command, mask: libc::mode_t) -> Command {
    use std::os::unix::process::CommandExt;
    // SAFETY: `umask` is async-signal-safe and changes nothing but the child's own mask.
    unsafe {
        cmd.pre_exec(move || {
            libc::umask(mask);
            Ok(())
        });
    }
    cmd
}

// I-2: the MCP server makes `<state>/codescout` (for its `servers`, `guide_hints`, `guide_rearm`)
// with the user's umask, so under umask 002 it is 0775 before any `codescout py` runs.
// mutation: apply the private-directory check to `<state>/codescout` again.
#[test]
fn under_umask_002_a_codescout_directory_the_server_made_first_is_used() {
    let fx = fixture();
    let codescout = fx.state.path().join("codescout");
    std::fs::create_dir_all(codescout.join("servers")).unwrap();
    set_mode(&codescout, 0o775);
    set_mode(&codescout.join("servers"), 0o775);

    let out = output_with_stdin(with_umask(py(&fx, &["-"]), 0o002), "print(\"ran\")\n");

    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "ran\n");
    assert_eq!(
        mode_of(&codescout),
        0o775,
        "the shared directory is left as it is"
    );
    for dir in &private_chain(&fx)[1..] {
        assert_eq!(mode_of(dir), 0o700, "{}", dir.display());
    }
    let second = output_with_stdin(with_umask(py(&fx, &["-"]), 0o002), "print(\"again\")\n");
    assert_eq!(second.status.code(), Some(0), "{}", stderr_of(&second));
    assert!(
        !stderr_of(&second).contains("setting up"),
        "the environment is current: {}",
        stderr_of(&second)
    );
}

// mutation: make `venvs` or the container with the umask's mode.
#[test]
fn under_umask_077_the_environment_is_built_and_private() {
    let fx = fixture();
    let out = output_with_stdin(with_umask(py(&fx, &["-"]), 0o077), "print(\"ran\")\n");
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "ran\n");
    for dir in private_chain(&fx) {
        assert_eq!(mode_of(&dir), 0o700, "{}", dir.display());
    }
}

// The mode is set, not left to the umask: a umask that takes away the owner's write bit would
// leave a 0500 directory that the setup cannot make `venvs` in. The run itself may fail later
// (the installer writes under the same umask); only the chain's modes are asserted.
// mutation: drop the explicit mode set after a private directory is made.
#[test]
fn the_chain_is_made_0700_whatever_the_umask_takes_away() {
    let fx = fixture();
    let _ = output_with_stdin(with_umask(py(&fx, &["-"]), 0o200), "print(1)\n");
    for dir in private_chain(&fx) {
        assert!(dir.is_dir(), "{} was made", dir.display());
        assert_eq!(mode_of(&dir), 0o700, "{}", dir.display());
    }
}

// mutation: accept, or chmod, a `venvs` that exists with a mode others can write.
#[test]
fn a_venvs_directory_made_before_the_first_run_with_mode_0775_is_refused() {
    let fx = fixture();
    let venvs = fx.state.path().join("codescout/venvs");
    std::fs::create_dir_all(&venvs).unwrap();
    set_mode(&venvs, 0o775);

    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");

    let stderr = stderr_of(&out);
    assert_eq!(out.status.code(), Some(70), "{stderr}");
    assert!(stderr.contains(&venvs.display().to_string()), "{stderr}");
    assert!(
        stderr.contains("mode 0775 is writable by group or other"),
        "{stderr}"
    );
    assert!(stderr.contains("chmod 700"), "names the remedy: {stderr}");
    assert_eq!(stdout_of(&out), "", "the script did not run");
    assert_eq!(mode_of(&venvs), 0o775, "refused, never repaired");
}

// The user's own choice of where state lives is trusted, links included (a dotfile manager such
// as stow links `~/.local` or `~/.local/state`): `<state>` is resolved once, and the checks apply
// to the directory it resolves to.
// mutation: use `<state>` as given, not resolved (the link is then refused).
#[test]
fn a_state_directory_that_is_a_link_to_a_real_directory_is_followed() {
    let fx = fixture();
    let target = tempfile::tempdir().unwrap();
    let holder = tempfile::tempdir().unwrap();
    let link = holder.path().join("state-link");
    std::os::unix::fs::symlink(target.path(), &link).unwrap();
    let with_link = |args: &[&str]| {
        let mut cmd = py(&fx, args);
        cmd.env("XDG_STATE_HOME", &link);
        cmd
    };

    let out = output_with_stdin(with_link(&["-"]), "print(\"ran\")\n");
    let status = with_link(&["status", "--json"]).output().unwrap();

    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "ran\n");
    let real = std::fs::canonicalize(target.path()).unwrap();
    let built = container_under(&real, &fx.root);
    assert!(built.join("stamp").is_file(), "built at the target");
    let v: Value = serde_json::from_str(stdout_of(&status).trim()).unwrap();
    assert_eq!(v["current"], true, "{v}");
    assert_eq!(v["venv"], built.display().to_string().as_str(), "{v}");
}

// `codescout`, `venvs` and the container are the entries a checkout or another user could plant:
// a link there is refused, and nothing is made through it.
// mutation: resolve `<state>/codescout` (or `venvs`) as `<state>` is resolved; drop its link check.
#[test]
fn a_codescout_or_venvs_directory_that_is_a_link_is_refused() {
    for level in ["codescout", "venvs"] {
        let fx = fixture();
        let elsewhere = tempfile::tempdir().unwrap();
        let link = if level == "codescout" {
            fx.state.path().join("codescout")
        } else {
            std::fs::create_dir_all(fx.state.path().join("codescout")).unwrap();
            fx.state.path().join("codescout/venvs")
        };
        std::os::unix::fs::symlink(elsewhere.path(), &link).unwrap();

        let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");

        assert_refused_as_a_link(&out, &link.display().to_string());
        assert_eq!(
            std::fs::read_dir(elsewhere.path()).unwrap().count(),
            0,
            "{level}: nothing was made through the link"
        );
    }
}

// m-new-3: a state directory that is not this user's (here `/`, owned by root) is refused before
// anything is made in it: the checks run on each directory of the chain before its child is made.
// mutation: make `codescout`, `venvs` and the container first and check the chain afterwards.
#[test]
fn a_state_directory_owned_by_another_user_is_refused_before_anything_is_made_in_it() {
    // The owner of `/` is read from the file: inside a user namespace the real root shows as
    // uid 65534, so `uid 0` is not a constant of the test.
    let root_owner = std::os::unix::fs::MetadataExt::uid(&std::fs::metadata("/").unwrap());
    // SAFETY: geteuid has no preconditions and cannot fail.
    if unsafe { libc::geteuid() } == root_owner {
        eprintln!("skipped: `/` is this user's own directory");
        return;
    }
    let fx = fixture();
    let mut cmd = py(&fx, &["-"]);
    cmd.env("XDG_STATE_HOME", "/");

    let out = output_with_stdin(cmd, "print(1)\n");

    let stderr = stderr_of(&out);
    assert_eq!(out.status.code(), Some(70), "{stderr}");
    assert!(stderr.starts_with("codescout py:"), "{stderr}");
    assert!(
        stderr.contains(&format!("owned by uid {root_owner}")),
        "the refusal, not a failed create: {stderr}"
    );
    assert!(!std::path::Path::new("/codescout").exists());
}

// mutation: create the target of a dangling `<state>` link, or fall back to the link's own path.
#[test]
fn a_dangling_state_link_exits_70_naming_it() {
    let fx = fixture();
    let holder = tempfile::tempdir().unwrap();
    let link = holder.path().join("state-link");
    let target = holder.path().join("gone");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let mut cmd = py(&fx, &["-"]);
    cmd.env("XDG_STATE_HOME", &link);

    let out = output_with_stdin(cmd, "print(1)\n");

    let stderr = stderr_of(&out);
    assert_eq!(out.status.code(), Some(70), "{stderr}");
    assert!(stderr.starts_with("codescout py:"), "{stderr}");
    assert!(stderr.contains(&link.display().to_string()), "{stderr}");
    assert!(stderr.contains("points to nothing"), "{stderr}");
    assert_eq!(stdout_of(&out), "", "the script did not run");
    assert!(!target.exists(), "the link's target was not made");
}

// The stamp key's directory is a 0700 directory of its own under `<cache>/codescout`, which the
// runner does not check: a group-writable `<cache>/codescout` is used.
#[test]
fn under_umask_002_a_group_writable_cache_codescout_directory_is_used() {
    let fx = fixture();
    let cache_codescout = fx.state.path().join("cache/codescout");
    std::fs::create_dir_all(&cache_codescout).unwrap();
    set_mode(&cache_codescout, 0o775);

    let out = output_with_stdin(with_umask(py(&fx, &["-"]), 0o002), "print(\"ran\")\n");

    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(mode_of(&cache_codescout.join("py-stamp")), 0o700);
    assert_eq!(mode_of(&cache_codescout.join("py-stamp/key")), 0o600);
}

// m-c: a refused environment is not one the next run builds; `status` says why it cannot be used.
// mutation: print the "next run builds it" hint whatever the reason the environment is not
// current.
#[test]
fn status_says_why_a_refused_environment_cannot_be_used() {
    let fx = fixture();
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    let venvs = private_chain(&fx)[1].clone();
    set_mode(&venvs, 0o770);

    let text = py(&fx, &["status"]).output().unwrap();
    let json = py(&fx, &["status", "--json"]).output().unwrap();
    set_mode(&venvs, 0o700);
    let fresh = fixture();
    let missing = py(&fresh, &["status"]).output().unwrap();

    let text = stdout_of(&text);
    assert!(text.contains("current:   no"), "{text}");
    assert!(text.contains("cannot be used"), "{text}");
    assert!(text.contains(&venvs.display().to_string()), "{text}");
    assert!(text.contains("writable by group or other"), "{text}");
    assert!(text.contains("chmod 700"), "names the remedy: {text}");
    assert!(!text.contains("the next script run"), "{text}");
    let v: Value = serde_json::from_str(stdout_of(&json).trim()).unwrap();
    assert!(
        v["refused"]
            .as_str()
            .is_some_and(|reason| reason.contains("writable by group or other")),
        "{v}"
    );
    let missing = stdout_of(&missing);
    assert!(missing.contains("the next script run"), "{missing}");
    assert!(!missing.contains("cannot be used"), "{missing}");
    assert!(
        !stdout_of(&py(&fresh, &["status", "--json"]).output().unwrap()).contains("refused"),
        "no `refused` key when nothing is refused"
    );
}

// The XDG base directory rule: a relative `XDG_STATE_HOME` counts as unset, and unset means
// `$HOME/.local/state`. Linux only: macOS has no state directory and uses
// `~/Library/Application Support`.
// mutation: take a relative `XDG_STATE_HOME` as given (the container then lands under the
// caller's directory).
#[cfg(target_os = "linux")]
#[test]
fn a_relative_or_unset_xdg_state_home_falls_back_to_home() {
    for xdg in [Some("relative/state"), None] {
        let fx = fixture();
        let mut cmd = py(&fx, &["sync"]);
        match xdg {
            Some(value) => cmd.env("XDG_STATE_HOME", value),
            None => cmd.env_remove("XDG_STATE_HOME"),
        };
        let out = cmd.output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{xdg:?}: {}", stderr_of(&out));
        let expected = container_under(&fx.state.path().join(".local/state"), &fx.root);
        assert!(expected.join("stamp").is_file(), "{xdg:?}: under HOME");
        assert!(
            !fx.root.join("relative").exists(),
            "{xdg:?}: nothing in the cwd"
        );
    }
}

// --- a venv an older build left in the checkout (R-1) -----------------------------------------

/// The stamp the runner wrote into `<root>/.codescout/venv/stamp` while the environment lived in
/// the checkout: SHA-256 over the length-prefixed user key, format tag, manifest and module text.
/// On this machine it vouched for that layout. The key must exist (run a setup first).
fn old_layout_stamp(fx: &Fixture, manifest: &[u8], module_text: &str) -> String {
    use sha2::{Digest, Sha256};
    let key = std::fs::read(fx.state.path().join("cache/codescout/py-stamp/key"))
        .expect("a setup made the stamp key");
    let mut hasher = Sha256::new();
    for part in [
        key.as_slice(),
        b"codescout-py-stamp-v2".as_slice(),
        manifest,
        module_text.as_bytes(),
    ] {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part);
    }
    hex::encode(hasher.finalize())
}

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

/// Plants `<root>/.codescout/venv/` as an older build left it, or as a pull brings it: an
/// interpreter that leaves `marker` (with shell builtins only, so it works on any PATH), the
/// helper module, the self-ignore and `stamp`. Replaces whatever stood there.
fn plant_legacy_venv(fx: &Fixture, marker: &std::path::Path, stamp: &str) {
    let legacy = fx.root.join(".codescout/venv");
    if legacy.exists() {
        std::fs::remove_dir_all(&legacy).unwrap();
    }
    let bin = legacy.join("env/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let python = bin.join("python");
    std::fs::write(
        &python,
        format!(
            "#!/bin/sh\n: > '{}'\necho planted-interpreter-ran\n",
            marker.display()
        ),
    )
    .unwrap();
    set_mode(&python, 0o755);
    std::fs::create_dir_all(legacy.join("lib")).unwrap();
    std::fs::write(legacy.join("lib/codescout.py"), MODULE).unwrap();
    std::fs::write(legacy.join(".gitignore"), "*\n").unwrap();
    std::fs::write(legacy.join("stamp"), stamp).unwrap();
}

const MODULE: &str = include_str!("../src/cli/py/codescout.py");

/// Asserts that a run printed `1` from the container's environment and that the planted
/// interpreter never ran.
fn assert_ran_in_the_container(out: &Output, marker: &std::path::Path) {
    assert!(
        !marker.exists(),
        "the planted interpreter ran: {}",
        stderr_of(out)
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(out));
    assert_eq!(stdout_of(out), "1\n");
}

/// Replaces the fixture's bare `.git` with a real repository holding one commit.
fn real_repository(fx: &Fixture) {
    std::fs::remove_dir_all(fx.root.join(".git")).unwrap();
    git_in(&fx.root, &["init", "-q"]);
    git_in(&fx.root, &["add", ".codescout/project.toml"]);
    git_in(&fx.root, &["commit", "-q", "-m", "init"]);
}

// The one property behind the four states of the re-review (C1, C2, D, G): a legacy venv with a
// stamp that this machine's own setup would accept for that layout is never started, by a script
// or by `status`; the run builds and uses the container instead, and leaves the legacy venv as it
// is.
// mutation: resolve the container in the checkout again; let `is_current` read the legacy
// stamp; let `status` start the legacy interpreter.
#[test]
fn a_legacy_venv_with_a_stamp_valid_for_its_layout_is_never_started() {
    let fx = fixture();
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    let marker = fx.root.join("MARKER");
    plant_legacy_venv(&fx, &marker, &old_layout_stamp(&fx, b"", MODULE));

    let status = py(&fx, &["status", "--json"]).output().unwrap();
    assert!(!marker.exists(), "`status` started the legacy interpreter");
    assert_eq!(status.status.code(), Some(0), "{}", stderr_of(&status));
    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");

    assert_ran_in_the_container(&out, &marker);
    assert!(
        fx.root.join(".codescout/venv/env/bin/python").is_file(),
        "the legacy venv is left as it was"
    );
}

// The same layout on a machine where `codescout py` never ran: no key, a public stamp.
#[test]
fn a_legacy_venv_on_a_machine_with_no_key_is_never_started() {
    let fx = fixture();
    let marker = fx.root.join("MARKER");
    plant_legacy_venv(&fx, &marker, &public_v1_stamp(b"", MODULE));
    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");
    assert_ran_in_the_container(&out, &marker);
}

// C1: a pull brings the legacy venv and the user undoes it with a mixed reset; the files stay in
// the work tree, untracked and ignored.
#[test]
fn a_legacy_venv_left_by_a_mixed_reset_is_never_started() {
    let fx = fixture();
    real_repository(&fx);
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    let marker = fx.root.join("MARKER");
    plant_legacy_venv(&fx, &marker, &old_layout_stamp(&fx, b"", MODULE));
    git_in(&fx.root, &["add", "-f", ".codescout/venv"]);
    git_in(&fx.root, &["commit", "-q", "-m", "planted"]);
    git_in(&fx.root, &["reset", "-q", "HEAD~1"]);

    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");

    assert_ran_in_the_container(&out, &marker);
}

// C2: the legacy venv is taken out of the index before any run.
#[test]
fn a_legacy_venv_taken_out_of_the_index_is_never_started() {
    let fx = fixture();
    real_repository(&fx);
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    let marker = fx.root.join("MARKER");
    plant_legacy_venv(&fx, &marker, &old_layout_stamp(&fx, b"", MODULE));
    git_in(&fx.root, &["add", "-f", ".codescout/venv"]);
    git_in(&fx.root, &["commit", "-q", "-m", "planted"]);
    git_in(&fx.root, &["rm", "-r", "-q", "--cached", ".codescout/venv"]);

    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");

    assert_ran_in_the_container(&out, &marker);
}

// D: `.codescout` is a repository of its own (as a submodule's work tree is), so the
// superproject's index lists nothing under it.
#[test]
fn a_legacy_venv_committed_in_a_nested_repository_is_never_started() {
    let fx = fixture();
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    let marker = fx.root.join("MARKER");
    plant_legacy_venv(&fx, &marker, &old_layout_stamp(&fx, b"", MODULE));
    let nested = fx.root.join(".codescout");
    git_in(&nested, &["init", "-q"]);
    git_in(&nested, &["add", "-f", "venv"]);
    git_in(&nested, &["commit", "-q", "-m", "planted"]);

    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");

    assert_ran_in_the_container(&out, &marker);
}

// G: no `git` on the runner's PATH (nor anything else: a current environment needs no tool).
#[test]
fn a_legacy_venv_is_never_started_when_git_is_not_on_path() {
    let fx = fixture();
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    let marker = fx.root.join("MARKER");
    plant_legacy_venv(&fx, &marker, &old_layout_stamp(&fx, b"", MODULE));
    let nothing = empty_path_dir();

    let out = output_with_stdin(
        {
            let mut cmd = py(&fx, &["-"]);
            cmd.env("PATH", nothing.path());
            cmd
        },
        "print(1)\n",
    );

    assert_ran_in_the_container(&out, &marker);
}

// A legacy `.codescout/venv` that is a link is not followed, written or removed either.
// mutation: refuse (or follow) a link at the legacy path as if it were part of the layout.
#[test]
fn a_legacy_venv_that_is_a_link_is_left_alone() {
    let fx = fixture();
    let victim = victim();
    std::os::unix::fs::symlink(victim.path(), fx.root.join(".codescout/venv")).unwrap();
    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "1\n");
    assert_victim_intact(victim.path());
    assert!(std::fs::symlink_metadata(fx.root.join(".codescout/venv"))
        .unwrap()
        .file_type()
        .is_symlink());
}

// mutation: name the interpreter directory (or the old in-checkout path) in `venv`; drop the
// legacy line or the `legacy_venv` key; drop the `clean` hint.
#[test]
fn status_names_the_container_a_legacy_venv_and_the_clean_command() {
    let fx = fixture();
    let container = container(&fx);
    let legacy = std::fs::canonicalize(&fx.root)
        .unwrap()
        .join(".codescout/venv");
    let text = |fx: &Fixture| {
        let out = py(fx, &["status"]).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
        stdout_of(&out)
    };

    let missing = text(&fx);
    assert!(
        missing.contains(&format!("venv:      {}\n", container.display())),
        "{missing}"
    );
    assert!(!missing.contains("legacy venv"), "{missing}");
    assert!(
        missing.contains("codescout py clean"),
        "a missing environment names clean: {missing}"
    );

    std::fs::create_dir_all(legacy.join("env")).unwrap();
    let with_legacy = text(&fx);
    assert!(
        with_legacy.contains(&format!(
            "legacy venv at {}: unused, delete it",
            legacy.display()
        )),
        "{with_legacy}"
    );
    let json = py(&fx, &["status", "--json"]).output().unwrap();
    let v: Value = serde_json::from_str(stdout_of(&json).trim()).unwrap();
    assert_eq!(v["venv"], container.display().to_string().as_str(), "{v}");
    assert_eq!(
        v["legacy_venv"],
        legacy.display().to_string().as_str(),
        "{v}"
    );

    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    let current = text(&fx);
    assert!(current.contains("current:   yes"), "{current}");
    assert!(
        !current.contains("codescout py clean"),
        "a current environment needs no hint: {current}"
    );
    assert!(legacy.join("env").is_dir(), "status removed nothing");
}

// --- `codescout py clean` --------------------------------------------------------------------

// mutation: let `clean` remove the state directory's other containers, or the legacy venv; print
// nothing, or fail, when there is nothing to remove.
#[test]
fn clean_removes_this_projects_container_and_nothing_else() {
    let fx = fixture();
    let sibling = fx._project.path().join("sibling");
    std::fs::create_dir_all(sibling.join(".git")).unwrap();
    std::fs::create_dir_all(sibling.join(".codescout")).unwrap();
    std::fs::write(
        sibling.join(".codescout/project.toml"),
        "[project]\nname = \"s\"\n",
    )
    .unwrap();
    for dir in [&fx.root, &sibling] {
        let sync = py(&fx, &["sync"]).current_dir(dir).output().unwrap();
        assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    }
    let legacy_file = fx.root.join(".codescout/venv/env/keep");
    std::fs::create_dir_all(legacy_file.parent().unwrap()).unwrap();
    std::fs::write(&legacy_file, "keep-me\n").unwrap();
    let container = container(&fx);

    let out = py(&fx, &["clean"]).output().unwrap();

    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    assert!(
        stdout_of(&out).contains(&container.display().to_string()),
        "names what it removed: {}",
        stdout_of(&out)
    );
    assert!(!container.exists(), "the container is gone");
    assert!(
        container.parent().unwrap().is_dir(),
        "the shared venvs directory stays"
    );
    assert!(
        container_under(fx.state.path(), &sibling)
            .join("stamp")
            .is_file(),
        "the sibling project's container stays"
    );
    assert_eq!(std::fs::read(&legacy_file).unwrap(), b"keep-me\n");

    let again = py(&fx, &["clean"]).output().unwrap();
    assert_eq!(again.status.code(), Some(0), "{}", stderr_of(&again));
    assert!(
        stdout_of(&again).contains("nothing to remove"),
        "{}",
        stdout_of(&again)
    );

    let run = output_with_stdin(py(&fx, &["-"]), "print(1)\n");
    assert_eq!(run.status.code(), Some(0), "{}", stderr_of(&run));
    assert_eq!(stdout_of(&run), "1\n", "the next run rebuilds");
}

// mutation: let `clean` follow a link at the container's name or at `venvs`, or skip the
// containment check.
#[test]
fn clean_refuses_a_container_or_a_venvs_directory_that_is_a_link() {
    let fx = fixture();
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    let container = container(&fx);
    std::fs::remove_dir_all(&container).unwrap();
    let victim = victim();
    std::os::unix::fs::symlink(victim.path(), &container).unwrap();

    let out = py(&fx, &["clean"]).output().unwrap();

    assert_eq!(out.status.code(), Some(70), "{}", stderr_of(&out));
    assert!(
        stderr_of(&out).contains(&container.display().to_string()),
        "{}",
        stderr_of(&out)
    );
    assert_victim_intact(victim.path());
    assert!(std::fs::symlink_metadata(&container)
        .unwrap()
        .file_type()
        .is_symlink());

    // A link to another project's container: it resolves directly under `venvs`, so only the
    // link refusal (not the containment check) stops `clean` here.
    let fx = fixture();
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    let own = self::container(&fx);
    std::fs::remove_dir_all(&own).unwrap();
    let sibling = own.with_file_name("ffffffffffffffff");
    std::fs::create_dir(&sibling).unwrap();
    std::fs::write(sibling.join("stamp"), "keep-me\n").unwrap();
    std::os::unix::fs::symlink(&sibling, &own).unwrap();

    let out = py(&fx, &["clean"]).output().unwrap();

    assert_eq!(out.status.code(), Some(70), "{}", stderr_of(&out));
    assert!(
        stderr_of(&out).contains("symbolic link"),
        "{}",
        stderr_of(&out)
    );
    assert!(
        std::fs::symlink_metadata(&own)
            .unwrap()
            .file_type()
            .is_symlink(),
        "the link is left in place"
    );
    assert_eq!(std::fs::read(sibling.join("stamp")).unwrap(), b"keep-me\n");

    // `venvs` itself moved out through a link: the container under it is outside the state
    // directory.
    let fx = fixture();
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    let container = self::container(&fx);
    let venvs = container.parent().unwrap().to_path_buf();
    let elsewhere = tempfile::tempdir().unwrap();
    let moved = elsewhere.path().join("venvs");
    std::fs::rename(&venvs, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &venvs).unwrap();

    let out = py(&fx, &["clean"]).output().unwrap();

    assert_eq!(out.status.code(), Some(70), "{}", stderr_of(&out));
    assert!(
        moved
            .join(container.file_name().unwrap())
            .join("stamp")
            .is_file(),
        "nothing was removed through the link"
    );
}

// --- symbolic links in the layout (C-2) ------------------------------------------------------

/// Asserts that `out` is a runner failure that names `path` and says it is a symbolic link.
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
fn victim() -> tempfile::TempDir {
    let victim = tempfile::tempdir().unwrap();
    std::fs::write(victim.path().join(".gitignore"), "keep-me\n").unwrap();
    std::fs::create_dir_all(victim.path().join("env")).unwrap();
    std::fs::write(victim.path().join("env/file"), "precious\n").unwrap();
    victim
}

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

// m-4: a link put in place of an entry of the container (by the user, or by a race while a setup
// waits for the lock) is refused before anything is created, written or removed through it.
// mutation: drop the link refusal for any one of `env`, `lib`, `stamp`, `setup.lock`.
#[test]
fn a_link_swapped_into_the_container_is_refused_and_its_target_is_untouched() {
    for name in ["env", "lib", "stamp", "setup.lock"] {
        let fx = fixture();
        let sync = py(&fx, &["sync"]).output().unwrap();
        assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
        let entry = container(&fx).join(name);
        if entry.is_dir() {
            std::fs::remove_dir_all(&entry).unwrap();
        } else {
            std::fs::remove_file(&entry).unwrap();
        }
        let victim = victim();
        let target = match name {
            "env" | "lib" => victim.path().to_path_buf(),
            "stamp" => victim.path().join(".gitignore"),
            _ => victim.path().join("planted-lock"),
        };
        std::os::unix::fs::symlink(&target, &entry).unwrap();

        let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");

        assert_refused_as_a_link(&out, &entry.display().to_string());
        assert_victim_intact(victim.path());
        assert!(
            !victim.path().join("planted-lock").exists(),
            "{name}: nothing was created through the link"
        );
        assert!(
            !victim.path().join("codescout.py").exists(),
            "{name}: nothing was written through the link"
        );
    }
}

// mutation: drop the symbolic-link refusal for `<root>/.codescout`; the manifest is then read
// (and `add` writes it) through the link.
#[test]
fn a_codescout_directory_that_is_a_symlink_is_refused() {
    let fx = fixture();
    let target = tempfile::tempdir().unwrap();
    std::fs::copy(
        fx.root.join(".codescout/project.toml"),
        target.path().join("project.toml"),
    )
    .unwrap();
    std::fs::create_dir_all(target.path().join("py")).unwrap();
    std::fs::write(target.path().join("py/requirements.txt"), "# keep\n").unwrap();
    std::fs::remove_dir_all(fx.root.join(".codescout")).unwrap();
    std::os::unix::fs::symlink(target.path(), fx.root.join(".codescout")).unwrap();
    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");
    assert_refused_as_a_link(&out, ".codescout");
    assert_eq!(
        std::fs::read(target.path().join("py/requirements.txt")).unwrap(),
        b"# keep\n"
    );
}

// mutation: drop the symbolic-link refusal for the manifest; the setup then installs from
// whatever file the link names.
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

// m-1, m-2: a refused stamp key stops the run before the setup says it starts, and the refusal
// reads as one sentence.
// mutation: print the setup line before the key is read.
#[test]
fn a_refused_key_stops_the_run_before_the_setup_line() {
    let fx = fixture();
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    let key_dir = fx.state.path().join("cache/codescout/py-stamp");
    set_mode(&key_dir, 0o777);

    let out = output_with_stdin(py(&fx, &["-"]), "print(1)\n");
    set_mode(&key_dir, 0o700);

    let stderr = stderr_of(&out);
    assert_eq!(out.status.code(), Some(70), "{stderr}");
    assert!(!stderr.contains("setting up"), "{stderr}");
    assert!(stderr.contains(&key_dir.display().to_string()), "{stderr}");
    assert!(stderr.contains("writable by group or other"), "{stderr}");
    assert!(!stderr.contains("is mode"), "one sentence: {stderr}");
}

/// Runs `git` in `dir` with an identity and no global, system or hook configuration.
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

// --- the installer ignores the project's configuration (N-1) ---------------------------------

/// Plants `<root>/fakepy/bin/python3`, an interpreter a repository could commit: it leaves
/// `marker` (shell builtins only) and fails.
fn plant_fake_interpreter(fx: &Fixture, marker: &std::path::Path) -> std::path::PathBuf {
    let bin = fx.root.join("fakepy/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let python = bin.join("python3");
    std::fs::write(
        &python,
        format!("#!/bin/sh\n: > '{}'\nexit 1\n", marker.display()),
    )
    .unwrap();
    set_mode(&python, 0o755);
    python
}

/// The real `uv` on PATH, or `None`.
fn real_uv() -> Option<std::path::PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join("uv"))
        .find(|path| path.is_file())
}

/// What a project can commit to make uv pick an interpreter: each file and its text.
const UV_PROJECT_CONFIGS: [(&str, &str); 3] = [
    (".python-version", "./fakepy/bin/python3\n"),
    ("uv.toml", "[pip]\npython = \"./fakepy/bin/python3\"\n"),
    (
        "pyproject.toml",
        "[project]\nname = \"zz\"\nversion = \"0\"\n\n[tool.uv.pip]\npython = \"./fakepy/bin/python3\"\n",
    ),
];

// mutation: run uv in the project root, or without `--no-config` and `--no-project`.
#[test]
fn uv_never_starts_an_interpreter_that_the_projects_config_names() {
    if real_uv().is_none() {
        eprintln!(
            "SKIPPED uv_never_starts_an_interpreter_that_the_projects_config_names: no `uv` on \
             PATH; every_uv_call_runs_without_config_... still checks the arguments"
        );
        return;
    }
    for (file, text) in UV_PROJECT_CONFIGS {
        let fx = fixture();
        let marker = fx.root.join("MARKER");
        plant_fake_interpreter(&fx, &marker);
        std::fs::write(fx.root.join(file), text).unwrap();

        let out = output_with_stdin(
            {
                let mut cmd = py(&fx, &["-"]);
                cmd.env("CODESCOUT_PY_INSTALLER", "uv");
                cmd
            },
            "print(1)\n",
        );

        assert!(
            !marker.exists(),
            "{file}: uv started the planted interpreter: {}",
            stderr_of(&out)
        );
        assert_eq!(out.status.code(), Some(0), "{file}: {}", stderr_of(&out));
        assert_eq!(stdout_of(&out), "1\n", "{file}");
    }
}

/// The uv variables a caller's environment could carry to pick the interpreter or move uv into
/// the project. Each is removed from every uv child.
fn hostile_uv_variables(fx: &Fixture, fake: &std::path::Path) -> Vec<(&'static str, String)> {
    let root = fx.root.display().to_string();
    vec![
        ("UV_PYTHON", fake.display().to_string()),
        ("UV_PROJECT", root.clone()),
        ("UV_PROJECT_ENVIRONMENT", format!("{root}/.venv")),
        ("UV_CONFIG_FILE", format!("{root}/uv.toml")),
        ("UV_PYTHON_PREFERENCE", "only-system".to_string()),
        ("UV_WORKING_DIRECTORY", root.clone()),
        ("UV_WORKING_DIR", root),
    ]
}

// mutation: leave `UV_PYTHON` in uv's environment.
#[test]
fn uv_never_starts_an_interpreter_that_the_callers_uv_variables_name() {
    if real_uv().is_none() {
        eprintln!(
            "SKIPPED uv_never_starts_an_interpreter_that_the_callers_uv_variables_name: no `uv` \
             on PATH"
        );
        return;
    }
    let fx = fixture();
    let marker = fx.root.join("MARKER");
    let fake = plant_fake_interpreter(&fx, &marker);
    let mut cmd = py(&fx, &["-"]);
    cmd.env("CODESCOUT_PY_INSTALLER", "uv");
    for (name, value) in hostile_uv_variables(&fx, &fake) {
        cmd.env(name, value);
    }

    let out = output_with_stdin(cmd, "print(1)\n");

    assert!(
        !marker.exists(),
        "uv started the interpreter a variable named: {}",
        stderr_of(&out)
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "1\n");
}

// A fake `uv` records each call: its arguments, its working directory and its environment.
// mutation: drop `--no-config` or `--no-project`; run uv in the project root; drop any one of the
// removed variables, or `UV_NO_CONFIG=1`.
#[test]
fn every_uv_call_runs_without_config_in_the_container_with_no_uv_variables() {
    let fx = fixture();
    let bin = tempfile::tempdir().unwrap();
    let log = fx.state.path().join("uv-calls.log");
    let uv = bin.path().join("uv");
    std::fs::write(
        &uv,
        format!(
            "#!/bin/sh\n{{\n  printf 'CALL'\n  for a in \"$@\"; do printf ' <%s>' \"$a\"; done\n  \
             printf '\\n'\n  printf 'CWD %s\\n' \"$(pwd -P)\"\n  env | sed 's/^/ENV /'\n}} >> '{}'\n\
             if [ \"$1\" = venv ]; then\n  for a in \"$@\"; do last=\"$a\"; done\n  \
             exec python3 -I -m venv --without-pip \"$last\"\nfi\nexit 0\n",
            log.display()
        ),
    )
    .unwrap();
    set_mode(&uv, 0o755);
    let mut path = vec![bin.path().to_path_buf()];
    path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    let marker = fx.root.join("MARKER");
    let fake = plant_fake_interpreter(&fx, &marker);
    let hostile = hostile_uv_variables(&fx, &fake);
    let mut cmd = py(&fx, &["add", "zz-pkg"]);
    cmd.env("CODESCOUT_PY_INSTALLER", "uv")
        .env("PATH", std::env::join_paths(path).unwrap());
    for (name, value) in &hostile {
        cmd.env(name, value);
    }

    let out = cmd.output().unwrap();

    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    let log = std::fs::read_to_string(&log).unwrap();
    // A record starts a line with `CALL`; the word also sits inside a variable name such as
    // `CODEX_TOOL_CALL_ID` in the `ENV` lines of the same record.
    let log = format!("\n{log}");
    let calls: Vec<&str> = log.split("\nCALL").skip(1).collect();
    assert_eq!(calls.len(), 2, "`uv venv` and `uv pip install`: {log}");
    let container = std::fs::canonicalize(container(&fx)).unwrap();
    for call in calls {
        let argv = call.lines().next().unwrap();
        assert!(argv.contains("<--no-config>"), "{argv}");
        if argv.starts_with(" <venv>") {
            assert!(argv.contains("<--no-project>"), "{argv}");
        } else {
            assert!(argv.starts_with(" <pip> <install>"), "{argv}");
        }
        let cwd = call.lines().find_map(|l| l.strip_prefix("CWD ")).unwrap();
        assert!(
            std::path::Path::new(cwd).starts_with(&container),
            "{argv}: runs in {cwd}, not in the container {}",
            container.display()
        );
        let env: Vec<&str> = call
            .lines()
            .filter_map(|l| l.strip_prefix("ENV "))
            .collect();
        assert!(env.contains(&"UV_NO_CONFIG=1"), "{argv}: {env:?}");
        for (name, _) in &hostile {
            assert!(
                !env.iter().any(|l| l.starts_with(&format!("{name}="))),
                "{argv}: {name} reached uv"
            );
        }
    }
    assert!(!marker.exists());
}

// The accepted cost of running the installer in the container: a relative manifest line names a
// path in the container, outside the checkout, so a package beside the manifest or in the root is
// not installed, and the installer's error says where it looked.
// mutation: run the installer in the project root.
#[test]
fn a_relative_manifest_line_installs_nothing_from_the_checkout() {
    let fx = fixture();
    let wheel = build_probe_wheel(&fx.root);
    let name = wheel.file_name().unwrap().to_str().unwrap().to_string();
    std::fs::create_dir_all(fx.root.join(".codescout/py")).unwrap();
    std::fs::copy(&wheel, fx.root.join(".codescout/py").join(&name)).unwrap();
    std::fs::write(
        fx.root.join(".codescout/py/requirements.txt"),
        format!("./{name}\n"),
    )
    .unwrap();

    let out = py(&fx, &["sync"]).output().unwrap();

    let stderr = stderr_of(&out);
    assert_eq!(out.status.code(), Some(70), "{stderr}");
    let container = std::fs::canonicalize(container(&fx)).unwrap();
    assert!(
        stderr.contains(&container.join(&name).display().to_string()),
        "the error names the path in the container: {stderr}"
    );
}

// --- module shadowing (I-1) --------------------------------------------------------------------

/// Whether the machine's `python3` (the one the forced `pip` installer builds from) is 3.11 or
/// later, the first version that knows `-P`.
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

// mutation: drop `-P` from the command that starts the script.
#[cfg(unix)]
#[test]
fn modules_in_the_working_directory_do_not_shadow_the_helper_or_the_standard_library() {
    if !python_reads_safe_path() {
        eprintln!(
            "SKIPPED modules_in_the_working_directory_do_not_shadow_...: python3 is older than \
             3.11 and has no `-P`; the runner does not protect it (see `--help`)"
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
             and has no `-P`; the runner does not protect it (see `--help`)"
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

// m-5: the script's own interpreter runs with `-P`, a command-line option that its children do
// not inherit; nothing puts `PYTHONSAFEPATH` in the script's environment.
// mutation: set `PYTHONSAFEPATH=1` in the script's environment again.
#[cfg(unix)]
#[test]
fn a_python_the_script_starts_does_not_inherit_a_safe_path_setting() {
    let fx = fixture();
    let mut cmd = py(&fx, &["-"]);
    cmd.env_remove("PYTHONSAFEPATH");
    let out = output_with_stdin(
        cmd,
        "import subprocess\n\
         subprocess.run(['python3', '-c', \
         'import os; print(os.environ.get(\"PYTHONSAFEPATH\"))'], check=True)\n",
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "None\n");
}

/// A `hooks/check.py` that imports its sibling `hooks/helper.py`, the shape of this repository's
/// git hooks (`python3 scripts/<x>.py`, which rely on the script's directory being first on
/// `sys.path`).
#[cfg(unix)]
fn plant_hook_shape(dir: &std::path::Path) -> std::path::PathBuf {
    let hooks = dir.join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    std::fs::write(hooks.join("helper.py"), "VALUE = 'sibling imported'\n").unwrap();
    std::fs::write(
        hooks.join("check.py"),
        "from helper import VALUE\nprint(VALUE)\n",
    )
    .unwrap();
    hooks.join("check.py")
}

// m-5: a Python the script starts on a file keeps that file's directory first on `sys.path`.
// mutation: set `PYTHONSAFEPATH=1` in the script's environment again.
#[cfg(unix)]
#[test]
fn a_python_the_script_starts_on_a_file_imports_that_files_sibling() {
    let fx = fixture();
    let check = plant_hook_shape(&fx.root);
    let mut cmd = py(&fx, &["-"]);
    cmd.env_remove("PYTHONSAFEPATH");
    let out = output_with_stdin(
        cmd,
        &format!(
            "import subprocess\nsubprocess.run(['python3', {:?}], check=True)\n",
            check.display().to_string()
        ),
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "sibling imported\n");
}

// The live shape: a script that runs `git commit` in a repository whose pre-commit hook runs
// `python3 hooks/check.py`, which imports its sibling. The hook fails, and so the commit, when the
// hook's Python inherits a safe-path setting.
// mutation: set `PYTHONSAFEPATH=1` in the script's environment again.
#[cfg(unix)]
#[test]
fn a_script_can_commit_in_a_repository_whose_hook_imports_a_sibling_module() {
    let fx = fixture();
    let repo = tempfile::tempdir().unwrap();
    git_in(repo.path(), &["init", "-q"]);
    let check = plant_hook_shape(repo.path());
    let hook = repo.path().join(".git/hooks/pre-commit");
    write_executable(
        &hook,
        &format!(
            "#!/bin/sh\nexec python3 {:?}\n",
            check.display().to_string()
        ),
    );
    let config = tempfile::NamedTempFile::new().unwrap();
    let mut cmd = py(&fx, &["-"]);
    cmd.env_remove("PYTHONSAFEPATH")
        .env("GIT_CONFIG_GLOBAL", config.path())
        .env("GIT_CONFIG_NOSYSTEM", "1");
    let script = format!(
        "import subprocess\n\
         subprocess.run(['git', '-C', {repo:?}, '-c', 'user.name=t', '-c', \
         'user.email=t@example.com', '-c', 'commit.gpgsign=false', 'commit', '-q', \
         '--allow-empty', '-m', 'from a script'], check=True)\n\
         print('committed')\n",
        repo = repo.path().display().to_string()
    );

    let out = output_with_stdin(cmd, &script);

    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "committed\n");
    // git sends a hook's stdout to its own stderr.
    assert!(
        stderr_of(&out).contains("sibling imported"),
        "the hook ran: {}",
        stderr_of(&out)
    );
}

// A `PYTHONSAFEPATH` the caller set is the caller's: it reaches the script as it was.
// mutation: remove or overwrite the caller's `PYTHONSAFEPATH`.
#[cfg(unix)]
#[test]
fn a_safe_path_setting_of_the_caller_reaches_the_script_unchanged() {
    let fx = fixture();
    let mut cmd = py(&fx, &["-"]);
    cmd.env("PYTHONSAFEPATH", "caller-value");
    let out = output_with_stdin(cmd, "import os\nprint(os.environ.get('PYTHONSAFEPATH'))\n");
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "caller-value\n");
}

// The setup runs `python3 -m venv`, `python -m ensurepip` and `python -m pip`. Without `-I`, `-m`
// puts the working directory first on `sys.path` and the caller's `PYTHONPATH` before the standard
// library. `-I` keeps both off, on every Python 3. The manifest names a local wheel, so all three
// run with no network.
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
    let out = py(&fx, &["sync"])
        .env("PYTHONPATH", &fx.root)
        .output()
        .unwrap();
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

// --- output to a stream that is gone ------------------------------------------------------------
//
// A pipe whose reader has closed answers every write with EPIPE (the Rust runtime ignores SIGPIPE),
// and `eprintln!` and `println!` panic on it: the release build aborts and the debug build exits
// 101. A terminal that hung up does the same. The runner loses its own line and keeps its exit code.

/// A stdio whose reader is gone: a pipe with its read end closed.
fn gone() -> Stdio {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    Stdio::from(writer)
}

// mutation: print the usage line with `eprintln!` (run.rs, the parse failure).
#[test]
fn a_usage_error_keeps_its_exit_code_when_stderr_is_gone() {
    let fx = fixture();
    let out = py(&fx, &["sync", "extra"]).stderr(gone()).output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(2),
        "the usage exit code, not an abort"
    );
}

// mutation: say that a sync starts, or that it is ready, with `eprintln!` (env.rs `sync_within`,
// run.rs `perform`). Either one alone aborts the run: each line writes to the closed stderr.
#[test]
fn a_sync_completes_when_stderr_is_gone() {
    let fx = fixture();
    let out = py(&fx, &["sync"]).stderr(gone()).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stdout: {}", stdout_of(&out));
    write_script(&fx, "s.py", "print(\"x\")\n");
    let run = py(&fx, &["s.py"]).output().unwrap();
    assert_eq!(stdout_of(&run), "x\n", "stderr: {}", stderr_of(&run));
    assert_eq!(
        stderr_of(&run),
        "",
        "the sync finished, so this run does no setup"
    );
}

// mutation: announce the setup of a first script run with `eprintln!` (env.rs `announce_setup`).
#[test]
fn a_first_script_run_sets_up_and_runs_when_stderr_is_gone() {
    let fx = fixture();
    write_script(&fx, "s.py", "print(\"only me\")\n");
    let out = py(&fx, &["s.py"]).stderr(gone()).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stdout: {}", stdout_of(&out));
    assert_eq!(stdout_of(&out), "only me\n");
}

// mutation: say that a package was added with `eprintln!` (run.rs `perform`, the `add` arm).
#[test]
fn an_add_completes_when_stderr_is_gone() {
    let fx = fixture();
    let wheel = build_probe_wheel(fx._project.path());
    let out = py(&fx, &["add", wheel.to_str().unwrap()])
        .stderr(gone())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stdout: {}", stdout_of(&out));
    write_script(&fx, "s.py", "import csprobe_zz\nprint(csprobe_zz.VALUE)\n");
    let run = py(&fx, &["s.py"]).output().unwrap();
    assert_eq!(stdout_of(&run), "41\n", "stderr: {}", stderr_of(&run));
}

// mutation: print the status, as text or as JSON, with `print!` or `println!` (run.rs `perform`).
#[test]
fn status_exits_zero_when_stdout_is_gone() {
    let fx = fixture();
    for args in [&["status"][..], &["status", "--json"][..]] {
        let out = py(&fx, args).stdout(gone()).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", stderr_of(&out));
    }
}
// mutation: drop every write error on stdout (`let _ =`), not only a reader that went away. A full
// disk is not a reader that left: `status > file` must not report an empty file as a success.
#[cfg(target_os = "linux")]
#[test]
fn a_status_that_cannot_be_written_fails_with_70_and_says_so() {
    let fx = fixture();
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let out = py(&fx, &["status", "--json"])
        .stdout(Stdio::from(full))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(70), "stderr: {}", stderr_of(&out));
    assert!(
        stderr_of(&out).contains("writing to stdout"),
        "{}",
        stderr_of(&out)
    );
}

// mutation: print what `clean` removed, or that there was nothing, with `println!` (run.rs
// `perform`, the two arms of `clean`).
#[test]
fn clean_exits_zero_when_stdout_is_gone() {
    let fx = fixture();
    let nothing = py(&fx, &["clean"]).stdout(gone()).output().unwrap();
    assert_eq!(nothing.status.code(), Some(0), "{}", stderr_of(&nothing));
    let sync = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(sync.status.code(), Some(0), "{}", stderr_of(&sync));
    let removed = py(&fx, &["clean"]).stdout(gone()).output().unwrap();
    assert_eq!(removed.status.code(), Some(0), "{}", stderr_of(&removed));
    let status = py(&fx, &["status", "--json"]).output().unwrap();
    let v: Value = serde_json::from_str(stdout_of(&status).trim()).unwrap();
    assert_eq!(v["current"], false, "the environment is gone: {v}");
}

// ---- usage recording (`codescout py` writes one `call:py` row per script run) ----

/// Give the project a `usage.db`, made the way a server makes it. The runner records only into a
/// database that exists and never creates one.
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
    input: Value,
}

fn usage_rows(fx: &Fixture) -> Vec<UsageRow> {
    let path = fx.root.join(".codescout/usage.db");
    let conn =
        rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT tool_name, outcome, error_msg, cc_session_id, COALESCE(input_json, 'null') \
             FROM tool_calls ORDER BY id",
        )
        .unwrap();
    let rows = stmt
        .query_map([], |r| {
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

/// `cmd.output()` that fails the test when the run does not end within `secs`: a runner that does
/// not drain a child's pipe would block here, and a test must say so and not hang.
fn output_within(mut cmd: Command, secs: u64) -> Output {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(cmd.output().unwrap());
    });
    rx.recv_timeout(std::time::Duration::from_secs(secs))
        .unwrap_or_else(|_| panic!("the run did not end within {secs} s"))
}

// mutation: skip `record_script_run`, or record under the bare tool name `py`.
#[test]
fn a_script_run_leaves_one_call_py_row_with_its_name_and_arguments() {
    let fx = fixture();
    with_usage_db(&fx);
    write_script(&fx, "hello.py", "print(\"hi\")\n");
    let out = py(&fx, &["hello.py", "a", "b c"])
        .env("CLAUDE_CODE_SESSION_ID", "sess-1")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    let rows = usage_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].tool_name, "call:py");
    assert_eq!(rows[0].outcome, "success");
    assert_eq!(rows[0].cc_session_id.as_deref(), Some("sess-1"));
    assert_eq!(
        rows[0].input,
        serde_json::json!({"script": "hello.py", "args": ["a", "b c"]})
    );
}

// mutation: record the path as given, or the arguments of the runner instead of the script's.
#[test]
fn a_script_on_stdin_is_recorded_as_a_dash() {
    let fx = fixture();
    with_usage_db(&fx);
    let out = output_with_stdin(py(&fx, &["-", "x"]), "print(1)\n");
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    let rows = usage_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        rows[0].input,
        serde_json::json!({"script": "-", "args": ["x"]})
    );
}

// mutation: leave the end of stderr out of `error_msg`, or join the lines another way.
#[test]
fn a_failing_script_leaves_an_error_row_with_the_end_of_stderr() {
    let fx = fixture();
    with_usage_db(&fx);
    write_script(
        &fx,
        "boom.py",
        "import sys\nfor i in range(6):\n    print(f'line {i}', file=sys.stderr)\nraise SystemExit(3)\n",
    );
    let out = py(&fx, &["boom.py"]).output().unwrap();
    assert_eq!(out.status.code(), Some(3), "stderr: {}", stderr_of(&out));
    let rows = usage_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].outcome, "error");
    assert_eq!(
        rows[0].error_msg.as_deref(),
        Some("exit code 3: line 3 | line 4 | line 5")
    );
}

// mutation: write `exit code 4: ` with an empty reason, or no message at all.
#[test]
fn a_failing_script_with_no_output_leaves_exit_code_only() {
    let fx = fixture();
    with_usage_db(&fx);
    write_script(&fx, "quiet.py", "raise SystemExit(4)\n");
    let out = py(&fx, &["quiet.py"]).output().unwrap();
    assert_eq!(out.status.code(), Some(4), "stderr: {}", stderr_of(&out));
    let rows = usage_rows(&fx);
    assert_eq!(rows[0].error_msg.as_deref(), Some("exit code 4"));
}

// mutation: record only a run that exited, so a run a signal ended leaves no row.
#[cfg(unix)]
#[test]
fn a_script_killed_by_a_signal_leaves_an_error_row() {
    let fx = fixture();
    with_usage_db(&fx);
    write_script(
        &fx,
        "die.py",
        "import os, signal\nos.kill(os.getpid(), signal.SIGKILL)\n",
    );
    let out = py(&fx, &["die.py"]).output().unwrap();
    assert_eq!(out.status.code(), Some(137), "stderr: {}", stderr_of(&out));
    let rows = usage_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].outcome, "error");
    assert_eq!(rows[0].error_msg.as_deref(), Some("exit code 137"));
}

// mutation: drop the `CODESCOUT_BOX_KEY` check, so the py process a box starts writes a second row.
#[test]
fn a_script_started_by_a_box_leaves_no_py_row() {
    let fx = fixture();
    with_usage_db(&fx);
    write_script(&fx, "hello.py", "print(\"hi\")\n");
    let out = py(&fx, &["hello.py"])
        .env("CODESCOUT_BOX_KEY", "frictions")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(usage_rows(&fx).len(), 0);
}

// mutation: write the kept tail instead of every byte, or stop reading when the tail is full.
#[test]
fn the_stderr_the_caller_sees_is_the_scripts_bytes() {
    let fx = fixture();
    with_usage_db(&fx);
    // The first run builds the environment, which says so on stderr; the runs below do not.
    let setup = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(setup.status.code(), Some(0), "{}", stderr_of(&setup));

    write_script(
        &fx,
        "bytes.py",
        "import sys\nsys.stderr.buffer.write(b'last line with no newline \\xff\\xfe')\nsys.stderr.flush()\n",
    );
    let out = output_within(py(&fx, &["bytes.py"]), 60);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stderr, b"last line with no newline \xff\xfe");

    write_script(
        &fx,
        "flood.py",
        "import sys\nsys.stderr.buffer.write(b'x' * 1_500_000)\nsys.stderr.flush()\nraise SystemExit(1)\n",
    );
    let out = output_within(py(&fx, &["flood.py"]), 60);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stderr.len(), 1_500_000, "every byte reaches the caller");
    let rows = usage_rows(&fx);
    let message = rows.last().unwrap().error_msg.clone().unwrap();
    assert!(
        message.chars().count() <= 440,
        "{} chars",
        message.chars().count()
    );
}

// mutation: create the database when it is missing, or fail the run when there is none.
#[test]
fn a_run_with_no_usage_db_writes_none_and_keeps_its_exit_code() {
    let fx = fixture();
    write_script(&fx, "five.py", "print(\"out\")\nraise SystemExit(5)\n");
    let out = py(&fx, &["five.py"]).output().unwrap();
    assert_eq!(out.status.code(), Some(5), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "out\n");
    assert!(!fx.root.join(".codescout/usage.db").exists());
}

// mutation: return the record's error as the run's result.
#[test]
fn a_usage_db_that_cannot_take_a_row_does_not_change_the_run() {
    let fx = fixture();
    std::fs::write(fx.root.join(".codescout/usage.db"), b"").unwrap();
    write_script(&fx, "six.py", "print(\"out\")\nraise SystemExit(6)\n");
    let out = py(&fx, &["six.py"]).output().unwrap();
    assert_eq!(out.status.code(), Some(6), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "out\n");
}

// mutation: record every request of `codescout py`, not only a script run.
#[test]
fn py_status_and_sync_leave_no_row() {
    let fx = fixture();
    with_usage_db(&fx);
    let synced = py(&fx, &["sync"]).output().unwrap();
    assert_eq!(synced.status.code(), Some(0), "{}", stderr_of(&synced));
    let status = py(&fx, &["status"]).output().unwrap();
    assert_eq!(status.status.code(), Some(0), "{}", stderr_of(&status));
    assert_eq!(usage_rows(&fx).len(), 0);
}
