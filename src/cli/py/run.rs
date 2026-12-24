//! The runner behind `codescout py`: parses the command line, sets the environment up when it is
//! not current, and runs a script in it.
//!
//! Stdout belongs to the script. Nothing here writes to stdout while a script runs; the runner's
//! own messages (setup progress, failures) go to stderr, and only `status` and `clean` print to
//! stdout.

use std::ffi::OsString;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

use anyhow::{anyhow, bail, Context, Result};

use super::env::{self, Installer, PyEnv};
use super::out::{eprintln_or_lose, stdout_line, stdout_text};
use super::signals::{self, StoppedBySignal, Watch};
use super::PyArgs;
use crate::cli::tee::{reason_of, stdout_and_stderr_are_one_file, Sink, Tee};
use crate::usage::door;
use crate::util::self_exe::self_exe;

/// The exit code of a failure of the runner itself (no installer, a failed setup, a script that
/// cannot be started). A script's own exit code passes through unchanged.
pub const RUNNER_FAILURE_EXIT: i32 = 70;

/// The exit code of a command line the runner cannot read.
const USAGE_EXIT: i32 = 2;

/// The environment variable that forces the installer (`uv` or `pip`).
const INSTALLER_VARIABLE: &str = "CODESCOUT_PY_INSTALLER";

const USAGE: &str = "usage: codescout py [--project <dir>] <script.py> [args...]\n       \
     codescout py [--project <dir>] - [args...]    (the script is on stdin)\n       \
     codescout py [--project <dir>] add <package>...\n       \
     codescout py [--project <dir>] sync\n       \
     codescout py [--project <dir>] status [--json]\n       \
     codescout py [--project <dir>] clean";

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
enum Request<'a> {
    /// Run a script (`-` is stdin) with arguments.
    Script { path: &'a str, args: &'a [String] },
    /// Install packages and record them in the manifest.
    Add(&'a [String]),
    /// Rebuild the environment.
    Sync,
    /// Report on the environment.
    Status { json: bool },
    /// Remove this project's environment.
    Clean,
}

/// Reads the words after `py` (and its `--project` option). `Err` is the usage problem.
fn parse(rest: &[String]) -> Result<Request<'_>, String> {
    let Some((first, tail)) = rest.split_first() else {
        return Err("no script or subcommand given".to_string());
    };
    match first.as_str() {
        "add" if tail.is_empty() => Err("`add` needs at least one package".to_string()),
        "add" => Ok(Request::Add(tail)),
        "sync" if tail.is_empty() => Ok(Request::Sync),
        "sync" => Err("`sync` takes no arguments".to_string()),
        "clean" if tail.is_empty() => Ok(Request::Clean),
        "clean" => Err("`clean` takes no arguments".to_string()),
        "status" => match tail {
            [] => Ok(Request::Status { json: false }),
            [flag] if flag == "--json" => Ok(Request::Status { json: true }),
            _ => Err("`status` takes only `--json`".to_string()),
        },
        "-" => Ok(Request::Script {
            path: "-",
            args: tail,
        }),
        path if path.starts_with('-') => Err(format!(
            "{path:?} is not a script path: a path that starts with `-` is written `./{path}`"
        )),
        path => Ok(Request::Script { path, args: tail }),
    }
}

/// Runs the command and returns the process exit code. A run that a signal stopped
/// ([`StoppedBySignal`]) exits `128 + signal` and says so in one stderr line.
pub(super) fn execute(args: &PyArgs) -> i32 {
    let request = match parse(&args.rest) {
        Ok(request) => request,
        Err(problem) => {
            eprintln_or_lose(format_args!("codescout py: {problem}\n{USAGE}"));
            return USAGE_EXIT;
        }
    };
    match perform(args.project.as_deref(), request) {
        Ok(code) => code,
        Err(error) => {
            if let Some(StoppedBySignal(signal)) = error
                .chain()
                .find_map(|cause| cause.downcast_ref::<StoppedBySignal>())
                .copied()
            {
                eprintln_or_lose(format_args!("codescout py: stopped by signal {signal}"));
                return 128 + signal;
            }
            eprintln_or_lose(format_args!("codescout py: {error:#}"));
            RUNNER_FAILURE_EXIT
        }
    }
}

/// The request, run against the project's environment. `Ok` is the exit code.
fn perform(project: Option<&Path>, request: Request<'_>) -> Result<i32> {
    let start = match project {
        Some(dir) => dir.to_path_buf(),
        None => std::env::current_dir().context("reading the current directory")?,
    };
    let env = PyEnv::resolve(&start)?;
    let forced = forced_installer(std::env::var_os(INSTALLER_VARIABLE))?;
    let path = std::env::var_os("PATH");
    let installer = || env::detect_installer(path.as_deref(), forced.as_deref());

    match request {
        Request::Status { json } => {
            let report = env::status(&env, installer().ok().as_ref());
            if json {
                stdout_line(format_args!("{}", serde_json::to_string(&report)?))
                    .context("writing to stdout")?;
            } else {
                stdout_text(&render_status(&report)).context("writing to stdout")?;
            }
            Ok(0)
        }
        Request::Sync => {
            let installer = installer()?;
            env::sync(&env, &installer)?;
            eprintln_or_lose(format_args!("codescout py: the environment is ready"));
            Ok(0)
        }
        Request::Clean => {
            match env::clean(&env)? {
                env::Cleaned::Removed(path) => {
                    stdout_line(format_args!("removed {}", path.display()))
                        .context("writing to stdout")?
                }
                env::Cleaned::Nothing(path) => stdout_line(format_args!(
                    "nothing to remove: {} does not exist",
                    path.display()
                ))
                .context("writing to stdout")?,
            }
            Ok(0)
        }
        Request::Add(packages) => {
            let installer = installer()?;
            env::add(&env, &installer, packages)?;
            eprintln_or_lose(format_args!("codescout py: added {}", packages.join(" ")));
            Ok(0)
        }
        Request::Script { path: script, args } => {
            let started_at = crate::usage::db::now_timestamp();
            let timer = std::time::Instant::now();
            let mut tail = String::new();
            let result = (|| -> Result<i32> {
                // The check needs no installer, so a current environment runs with none on PATH.
                if !env::is_current(&env) {
                    let installer: Installer = installer()?;
                    env::ensure(&env, &installer)?;
                }
                run_script(&env, script, args, &mut tail)
            })();
            record_script_run(
                &env.root,
                script,
                args,
                &started_at,
                timer.elapsed(),
                &result,
                &tail,
            );
            result
        }
    }
}

/// `CODESCOUT_PY_INSTALLER`: unset is `None`; `uv` and `pip` are the allowed values.
fn forced_installer(value: Option<OsString>) -> Result<Option<String>> {
    let Some(value) = value else {
        return Ok(None);
    };
    match value.to_str() {
        Some(name @ ("uv" | "pip")) => Ok(Some(name.to_string())),
        _ => bail!(
            "{INSTALLER_VARIABLE} is {value:?}: the allowed values are `uv` and `pip` \
             (unset it to pick the installer from PATH)"
        ),
    }
}

/// Starts the environment's interpreter on `script` (`-` reads the script from stdin) with the
/// caller's stdin, stdout and working directory. Returns the script's exit code.
///
/// The script's stderr goes through a [`Tee`]: every byte reaches the caller's stderr unchanged, and
/// the last 4,096 bytes are put in `tail` for the usage row of a failed run. The script's stderr is
/// a pipe, not the caller's own stream, so a script that tests `isatty` on it sees a pipe; and a
/// process the script leaves running with that stderr loses it when the runner exits.
///
/// When the caller's stdout and stderr are one open file that is not a terminal (`2>&1` into a pipe
/// or a file), the script's two streams share one pipe, copied to the caller's stdout by one
/// [`Tee`]: the lines then arrive in the order the script wrote them, `tail` is the tail of both
/// streams, and the script's stdout is a pipe too. A terminal keeps the script's stdout as it is.
///
/// On Python 3.11 and later the interpreter gets `-P`, so it leaves the working directory (stdin)
/// or the script's own directory off `sys.path`, and a `codescout.py` or `json.py` there shadows
/// nothing. `-P` is a command-line option: the processes the script starts do not inherit it, so
/// a `python3 scripts/hook.py` that a `git commit` runs still imports its sibling modules. The
/// environment variable `PYTHONSAFEPATH` would be inherited, and the runner never sets it; a
/// value the caller set passes through unchanged.
///
/// On unix SIGINT, SIGTERM and SIGHUP that reach the runner go on to the script ([`signals`]),
/// in the runner's own process group; when one of them ends the script, the run is
/// [`StoppedBySignal`].
fn run_script(env: &PyEnv, script: &str, args: &[String], tail: &mut String) -> Result<i32> {
    let exe = self_exe().context("locating the codescout binary for the script")?;
    let python_path = python_path(&env.lib, std::env::var_os("PYTHONPATH"))?;
    let python = env.python();
    let mut command = Command::new(&python);
    command
        .args(safe_path_flag(env::python_version(env)?))
        .arg(script)
        .args(args)
        .env("CODESCOUT_BIN", exe)
        .env("CODESCOUT_PROJECT", &env.root)
        .env("PYTHONPATH", python_path);
    if let Some(client) = door::process_client_override() {
        command.env(door::CLIENT_ENV, client);
    }
    let shared = if stdout_and_stderr_are_one_file() && !std::io::stdout().is_terminal() {
        let (reader, writer) = std::io::pipe().context("making the pipe of the script")?;
        command.stdout(writer.try_clone()?).stderr(writer);
        Some(reader)
    } else {
        command.stderr(Stdio::piped());
        None
    };
    let watch = Watch::start();
    let mut child = watch.spawn(|| command.spawn()).with_context(|| {
        format!(
            "starting {}; run `codescout py sync` to rebuild the environment",
            python.display()
        )
    })?;
    // The command still holds the write end of a shared pipe: while it does, the tee never sees the
    // end of the stream.
    drop(command);
    let tee = match shared {
        Some(reader) => Some(Tee::start(reader, Sink::Stdout)),
        None => child
            .stderr
            .take()
            .map(|stream| Tee::start(stream, Sink::Stderr)),
    };
    let waited = watch.wait(&mut child);
    // Only after the child ended: its stream is closed then, and `finish` does not wait long.
    if waited.is_ok() {
        *tail = tee.map(Tee::finish).unwrap_or_default();
    }
    let (status, received) = waited.with_context(|| format!("waiting for {}", python.display()))?;
    if let Some(stopped) = signals::script_stopped(status, received) {
        return Err(stopped.into());
    }
    Ok(exit_code_of(status))
}

/// Writes the `call:py` row of one script run, unless a box started it (`CODESCOUT_BOX_KEY`: the box
/// writes the run's row, and the `py` it starts writes none). Never changes the run: a failure to
/// write goes to `tracing::warn!`, and no `usage.db` means no row.
///
/// The code is the script's own, `128 + signal` for a run a signal that reached the runner ended,
/// and 70 for a failure of the runner itself (its message is the reason).
fn record_script_run(
    root: &Path,
    script: &str,
    args: &[String],
    started_at: &str,
    elapsed: std::time::Duration,
    result: &Result<i32>,
    tail: &str,
) {
    if std::env::var("CODESCOUT_BOX_KEY").is_ok_and(|key| !key.is_empty()) {
        return;
    }
    let (code, reason) = match result {
        Ok(code) => (*code, reason_of(*code, "", tail)),
        Err(error) => match error
            .chain()
            .find_map(|cause| cause.downcast_ref::<StoppedBySignal>())
            .copied()
        {
            Some(StoppedBySignal(signal)) => (128 + signal, format!("stopped by signal {signal}")),
            None => (RUNNER_FAILURE_EXIT, format!("{error:#}")),
        },
    };
    let name = Path::new(script)
        .file_name()
        .map_or_else(|| script.to_string(), |n| n.to_string_lossy().into_owned());
    let input = serde_json::json!({ "script": name, "args": door::capped_args(args) });
    let session = crate::session_key::harness_session_id();
    let client = door::door_client_from_env();
    let latency_ms = i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX);
    if let Err(e) = door::record_run_with_client(
        root,
        "py",
        &input,
        started_at,
        latency_ms,
        session.as_deref().filter(|s| !s.is_empty()),
        &door::run_result(code, &reason),
        Some(&client),
    ) {
        tracing::warn!("the usage record of this run was not written: {e:#}");
    }
}

/// The first Python that knows `-P`. An older one would refuse the option, so it runs without it
/// and a module beside the script shadows the helper there, as `--help` says.
const SAFE_PATH_FLOOR: (u32, u32) = (3, 11);

/// `-P` for an interpreter of `version` that knows it; nothing for an older one.
fn safe_path_flag(version: (u32, u32)) -> Option<&'static str> {
    (version >= SAFE_PATH_FLOOR).then_some("-P")
}

/// `PYTHONPATH` for the script: the helper directory, then the caller's own value.
fn python_path(lib: &Path, existing: Option<OsString>) -> Result<OsString> {
    let mut entries: Vec<PathBuf> = vec![lib.to_path_buf()];
    // An empty value is not an entry: Python reads an empty entry as the current directory.
    if let Some(existing) = existing.filter(|value| !value.is_empty()) {
        entries.extend(std::env::split_paths(&existing));
    }
    std::env::join_paths(&entries).map_err(|e| {
        anyhow!(
            "the helper directory {} cannot go on PYTHONPATH: {e}",
            lib.display()
        )
    })
}

/// The exit code of the script; a script ended by a signal reports `128 + signal`, as a shell does.
fn exit_code_of(status: ExitStatus) -> i32 {
    if let Some(code) = status.code() {
        return code;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }
    RUNNER_FAILURE_EXIT
}

/// The plain-text form of `status`: a hint line when the environment is missing or stale (or,
/// when it is refused, why the next run fails instead), and a line for a legacy venv in the
/// checkout.
fn render_status(report: &env::Status) -> String {
    let mut text = format!(
        "venv:      {}\ninstaller: {}\npython:    {}\ncurrent:   {}\ndeclared:  {}\n",
        report.venv.display(),
        report.installer,
        report.python.as_deref().unwrap_or("none"),
        if report.current { "yes" } else { "no" },
        report.declared,
    );
    if let Some(reason) = &report.refused {
        text.push_str(&format!(
            "hint:      the environment cannot be used, and the next run fails: {reason}\n"
        ));
    } else if !report.current {
        text.push_str(
            "hint:      the next script run or `codescout py sync` builds it; \
             `codescout py clean` removes it\n",
        );
    }
    if let Some(legacy) = &report.legacy_venv {
        text.push_str(&format!(
            "legacy venv at {}: unused, delete it\n",
            legacy.display()
        ));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_path_is_a_script_and_the_rest_are_its_arguments() {
        let rest = words(&["s.py", "a", "--json", "b c"]);
        assert_eq!(
            parse(&rest),
            Ok(Request::Script {
                path: "s.py",
                args: &rest[1..]
            })
        );
    }

    #[test]
    fn a_dash_is_the_script_on_stdin() {
        let rest = words(&["-", "x"]);
        assert_eq!(
            parse(&rest),
            Ok(Request::Script {
                path: "-",
                args: &rest[1..]
            })
        );
    }

    #[test]
    fn the_three_words_are_subcommands_and_dot_slash_makes_them_scripts() {
        assert_eq!(parse(&words(&["sync"])), Ok(Request::Sync));
        assert_eq!(
            parse(&words(&["status"])),
            Ok(Request::Status { json: false })
        );
        assert_eq!(
            parse(&words(&["status", "--json"])),
            Ok(Request::Status { json: true })
        );
        assert_eq!(parse(&words(&["clean"])), Ok(Request::Clean));
        let packages = words(&["add", "requests", "rich"]);
        assert_eq!(parse(&packages), Ok(Request::Add(&packages[1..])));
        let rest = words(&["./add"]);
        assert_eq!(
            parse(&rest),
            Ok(Request::Script {
                path: "./add",
                args: &[]
            })
        );
        let rest = words(&["./clean"]);
        assert_eq!(
            parse(&rest),
            Ok(Request::Script {
                path: "./clean",
                args: &[]
            })
        );
    }

    #[test]
    fn a_command_line_the_runner_cannot_read_is_a_usage_problem() {
        for bad in [
            words(&[]),
            words(&["add"]),
            words(&["sync", "extra"]),
            words(&["clean", "--all"]),
            words(&["status", "--yaml"]),
            words(&["status", "--json", "x"]),
            words(&["-c", "print(1)"]),
        ] {
            assert!(parse(&bad).is_err(), "{bad:?} should be a usage problem");
        }
    }

    #[test]
    fn only_uv_and_pip_force_an_installer() {
        assert_eq!(forced_installer(None).unwrap(), None);
        assert_eq!(
            forced_installer(Some("uv".into())).unwrap(),
            Some("uv".to_string())
        );
        assert_eq!(
            forced_installer(Some("pip".into())).unwrap(),
            Some("pip".to_string())
        );
        for bad in ["conda", "", "UV", "uv "] {
            let err = forced_installer(Some(bad.into())).unwrap_err().to_string();
            assert!(err.contains("`uv` and `pip`"), "{bad:?}: {err}");
        }
    }

    #[test]
    fn the_helper_directory_comes_first_on_pythonpath() {
        let lib = Path::new("lib-dir");
        let joined = python_path(lib, None).unwrap();
        assert_eq!(std::env::split_paths(&joined).collect::<Vec<_>>(), [lib]);

        let existing = std::env::join_paths(["one", "two"]).unwrap();
        let joined = python_path(lib, Some(existing)).unwrap();
        assert_eq!(
            std::env::split_paths(&joined).collect::<Vec<_>>(),
            [lib, Path::new("one"), Path::new("two")]
        );
    }

    #[test]
    fn an_empty_pythonpath_adds_no_entry() {
        let joined = python_path(Path::new("lib-dir"), Some(OsString::new())).unwrap();
        assert_eq!(
            std::env::split_paths(&joined).count(),
            1,
            "an empty entry would put the current directory on the path"
        );
    }

    #[test]
    fn a_helper_directory_that_holds_the_separator_is_an_error_not_a_split() {
        // Unix joins with `:` and refuses an entry that holds one. Windows joins with `;` but quotes
        // such an entry; there the one character `join_paths` refuses is `"`.
        let bad = if cfg!(windows) { '"' } else { ':' };
        let lib = PathBuf::from(format!("a{bad}b"));
        let err = python_path(&lib, None).unwrap_err().to_string();
        assert!(err.contains("PYTHONPATH"), "{err}");
    }

    // m-5: `-P` from 3.11 on; an older interpreter runs without it (it would refuse the option).
    // mutation: pass `-P` to every version; move the floor.
    #[test]
    fn only_python_3_11_and_later_get_the_safe_path_option() {
        assert_eq!(safe_path_flag((3, 10)), None);
        assert_eq!(safe_path_flag((3, 11)), Some("-P"));
        assert_eq!(safe_path_flag((3, 14)), Some("-P"));
        assert_eq!(safe_path_flag((4, 0)), Some("-P"));
        assert_eq!(safe_path_flag((2, 7)), None);
    }

    #[test]
    fn status_prints_a_readable_block() {
        let mut report = env::Status {
            venv: PathBuf::from("/s/codescout/venvs/0123456789abcdef"),
            installer: "pip".to_string(),
            python: Some("Python 3.12.1".to_string()),
            current: true,
            declared: 2,
            legacy_venv: None,
            refused: None,
        };
        assert_eq!(
            render_status(&report),
            "venv:      /s/codescout/venvs/0123456789abcdef\ninstaller: pip\n\
             python:    Python 3.12.1\ncurrent:   yes\ndeclared:  2\n"
        );

        report.current = false;
        report.python = None;
        report.legacy_venv = Some(PathBuf::from("/p/.codescout/venv"));
        assert_eq!(
            render_status(&report),
            "venv:      /s/codescout/venvs/0123456789abcdef\ninstaller: pip\npython:    none\n\
             current:   no\ndeclared:  2\n\
             hint:      the next script run or `codescout py sync` builds it; \
             `codescout py clean` removes it\n\
             legacy venv at /p/.codescout/venv: unused, delete it\n"
        );

        // m-c: a refused environment gets the reason, not the promise of a build.
        report.legacy_venv = None;
        report.refused = Some("/s/codescout/venvs cannot hold the Python environment".to_string());
        assert_eq!(
            render_status(&report),
            "venv:      /s/codescout/venvs/0123456789abcdef\ninstaller: pip\npython:    none\n\
             current:   no\ndeclared:  2\n\
             hint:      the environment cannot be used, and the next run fails: \
             /s/codescout/venvs cannot hold the Python environment\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_exit_code_of_a_finished_child_is_its_own() {
        let status = Command::new("sh").args(["-c", "exit 3"]).status().unwrap();
        assert_eq!(exit_code_of(status), 3);
    }
    #[cfg(unix)]
    #[test]
    fn a_child_ended_by_a_signal_reports_128_plus_the_signal() {
        let status = Command::new("sh")
            .args(["-c", "kill -9 $$"])
            .status()
            .unwrap();
        assert_eq!(status.code(), None, "the child was killed, not exited");
        assert_eq!(exit_code_of(status), 137);
    }
}
