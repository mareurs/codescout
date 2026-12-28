//! What lets a running server take a new release: `codescout start` as a small process that holds
//! the client's pipes and runs the server as its child.

pub mod marker;
#[cfg(unix)]
pub mod pump;
pub mod router;
#[cfg(unix)]
mod signals;
pub mod took_over;

#[cfg(unix)]
use std::ffi::{OsStr, OsString};
#[cfg(unix)]
use std::os::fd::AsFd;
#[cfg(unix)]
use std::path::{Path, PathBuf};

/// Whether the launcher puts a new release in place under a client of this name, the name in its
/// `initialize`.
pub(crate) fn swaps_under(client_name: Option<&str>) -> bool {
    matches!(
        client_name,
        Some("claude-code" | "antigravity-client" | "codex-mcp-client")
    )
}

/// Runs the launcher when `args`, all the arguments of this process, start a stdio server on a
/// machine that has a release marker, and gives the exit code. `None`: go on in this process.
///
/// Call it before the process has a second thread.
#[cfg(unix)]
pub fn run_if_needed(args: &[OsString]) -> Option<i32> {
    let cfg = config(
        args,
        marker::default_path()?,
        std::env::var_os("PATH").as_deref(),
    )?;
    // On an error here the server still runs, in this process.
    let client_in = std::io::stdin().as_fd().try_clone_to_owned().ok()?;
    let client_out = std::io::stdout().as_fd().try_clone_to_owned().ok()?;
    let wake = signals::catch().ok()?;
    Some(pump::run(cfg, client_in, client_out, wake))
}

/// `None`: no launcher is needed, or its program is not found.
#[cfg(unix)]
fn config(args: &[OsString], marker: PathBuf, path_var: Option<&OsStr>) -> Option<pump::Config> {
    let (name, args) = args.split_first()?;
    let (command, args) = args.split_at(start_over_stdio(args)?);
    if !marker.exists() {
        return None;
    }
    Some(pump::Config {
        program: find_program(name, path_var)?,
        command: command.to_vec(),
        args: args.to_vec(),
        client_pid: crate::platform::parent_pid(),
        marker,
        slots: crate::tools::rendezvous::default_servers_dir()?,
        times: pump::Times::default(),
        restarts: 3,
    })
}

/// How many words lead up to `start`, itself included, when these arguments run a stdio server
/// that no launcher started. `start` with a request for its help does not.
#[cfg(unix)]
fn start_over_stdio(args: &[OsString]) -> Option<usize> {
    let mut words = args.iter().map(|arg| arg.to_str().unwrap_or_default());
    // `--client <name>` may stand before the command.
    loop {
        match words.next()? {
            "start" => break,
            "--client" => drop(words.next()),
            word if word.starts_with("--client=") => {}
            _ => return None,
        }
    }
    let command = args.len() - words.len();
    let mut stdio = true;
    while let Some(word) = words.next() {
        let (option, value) = match word.split_once('=') {
            Some((option, value)) => (option, Some(value)),
            None => (word, None),
        };
        match option {
            "--transport" => stdio = value.or_else(|| words.next()) == Some("stdio"),
            "--launched-by" | "--help" | "-h" => return None,
            _ => {}
        }
    }
    (stdio && args.last().is_none_or(|last| last != "help")).then_some(command)
}

/// The program that the client named, by path or on the `PATH`. Its symlinks stay: they lead to
/// the installed build, also to the next one. What the `PATH` gives must be the program that runs
/// now: the client can have found that one by other means, and another build is not its choice.
#[cfg(unix)]
fn find_program(name: &OsStr, path_var: Option<&OsStr>) -> Option<PathBuf> {
    let path = Path::new(name);
    if path.components().count() > 1 {
        return std::path::absolute(path).ok().filter(|path| path.is_file());
    }
    let found = crate::cli::py::find_on_path(path_var, &[name.to_str()?])?;
    let running = std::env::current_exe().ok()?.canonicalize().ok()?;
    (found.canonicalize().ok()? == running).then_some(found)
}

/// Whether `launcher` is a launcher of this user that runs the process `server`: a `codescout`
/// over stdio that no launcher started, whose child `server` was started by a launcher. Only such
/// a process may get `SIGUSR1`, which ends a process that does not catch it, and a pid can be used
/// again.
#[cfg(unix)]
pub(crate) fn runs_server(launcher: u32, server: u32) -> bool {
    let (Some(parent), Some(child)) = (process(launcher), process(server)) else {
        return false;
    };
    let launched = |arg: &OsString| {
        arg.to_str()
            .is_some_and(|arg| arg == "--launched-by" || arg.starts_with("--launched-by="))
    };
    // SAFETY: `geteuid` takes nothing and cannot fail.
    parent.uid == unsafe { libc::geteuid() }
        && child.ppid == launcher
        && child.args.iter().any(launched)
        && parent.args.split_first().is_some_and(|(program, args)| {
            Path::new(program).file_name() == Some(OsStr::new("codescout"))
                && start_over_stdio(args).is_some()
        })
}

/// Tells the launcher at `pid` to take the marked release at its next moment. `false`: the signal
/// did not reach it.
#[cfg(unix)]
pub(crate) fn tell_to_take(pid: u32) -> bool {
    libc::pid_t::try_from(pid).is_ok_and(|pid| {
        // SAFETY: `kill` takes no pointer; a pid above 1 names one process.
        pid > 1 && unsafe { libc::kill(pid, libc::SIGUSR1) } == 0
    })
}

/// The ancestor pids of `start`, nearest first, stopping at pid 1, a missing process, a cycle, or
/// a hard depth bound.
#[cfg(unix)]
pub(crate) fn ancestors_of(start: u32) -> Vec<u32> {
    ancestors_with(start, parent_of)
}

#[cfg(unix)]
fn ancestors_with(start: u32, mut parent_fn: impl FnMut(u32) -> Option<u32>) -> Vec<u32> {
    // cap-class: NOT_A_CAP — cycle and runaway guard for a process-tree walk, never shapes a tool result
    const MAX_ANCESTOR_DEPTH: usize = 64;
    let mut chain = Vec::new();
    let mut pid = start;
    while pid > 1 && chain.len() < MAX_ANCESTOR_DEPTH {
        let Some(parent) = parent_fn(pid) else {
            break;
        };
        if parent <= 1 || parent == pid || parent == start || chain.contains(&parent) {
            break;
        }
        chain.push(parent);
        pid = parent;
    }
    chain
}

/// Parent pid of `pid`. Reads `/proc/<pid>/status` on Linux to avoid spawning `ps` per hop,
/// falling back to `process(pid)` elsewhere on Unix.
#[cfg(unix)]
fn parent_of(pid: u32) -> Option<u32> {
    #[cfg(target_os = "linux")]
    if let Ok(status) = std::fs::read_to_string(format!("/proc/{pid}/status")) {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("PPid:") {
                return rest.trim().parse().ok();
            }
        }
    }
    process(pid).map(|p| p.ppid)
}

#[cfg(unix)]
struct Process {
    ppid: u32,
    uid: u32,
    args: Vec<OsString>,
}

/// What `ps` says of the process `pid`. `None`: there is none. An argument with a space comes
/// apart, so a program under such a path is not taken for a launcher.
#[cfg(unix)]
fn process(pid: u32) -> Option<Process> {
    let out = std::process::Command::new("ps")
        .args(["-ww", "-o", "ppid=", "-o", "uid=", "-o", "args=", "-p"])
        .arg(pid.to_string())
        .output()
        .ok()
        .filter(|out| out.status.success())?;
    let mut words = std::str::from_utf8(&out.stdout).ok()?.split_whitespace();
    Some(Process {
        ppid: words.next()?.parse().ok()?,
        uid: words.next()?.parse().ok()?,
        args: words.map(OsString::from).collect(),
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A folder with a marker and a `codescout` that is the running program.
    fn installed() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("codescout");
        std::os::unix::fs::symlink(std::env::current_exe().unwrap(), &program).unwrap();
        let marker = dir.path().join("release.json");
        std::fs::write(&marker, "{}").unwrap();
        (dir, program, marker)
    }

    fn words(line: &str) -> Vec<OsString> {
        line.split_whitespace().map(OsString::from).collect()
    }

    #[test]
    fn only_a_start_over_stdio_needs_the_launcher() {
        let (dir, _, marker) = installed();
        let needs = |line: &str| {
            let path_var = Some(dir.path().as_os_str());
            config(&words(line), marker.clone(), path_var).is_some()
        };
        for line in [
            "codescout start",
            "codescout start --project /p --debug",
            "codescout start --transport stdio",
            "codescout start --transport=stdio",
            "codescout --client me start",
            "codescout --client=me start",
        ] {
            assert!(needs(line), "{line}");
        }
        for line in [
            "codescout",
            "codescout index",
            "codescout box start",
            "codescout start --transport http",
            "codescout start --transport=http --port 1",
            "codescout start --launched-by 7",
            "codescout start --launched-by=7",
            "codescout start --help",
            "codescout start -h",
            "codescout start help",
        ] {
            assert!(!needs(line), "{line}");
        }
    }

    #[test]
    fn without_a_marker_nothing_needs_the_launcher() {
        let (dir, _, marker) = installed();
        std::fs::remove_file(&marker).unwrap();
        let path_var = Some(dir.path().as_os_str());
        assert!(config(&words("codescout start"), marker, path_var).is_none());
    }

    #[test]
    fn the_child_gets_the_same_arguments_and_the_program_that_the_client_named() {
        let (dir, program, marker) = installed();
        let path_var = Some(dir.path().as_os_str());
        let found = config(&words("codescout start -p /p"), marker.clone(), path_var).unwrap();
        assert_eq!(found.program, program);
        assert_eq!(found.command, words("start"));
        assert_eq!(found.args, words("-p /p"));
        assert_eq!(found.client_pid, crate::platform::parent_pid());
        assert_eq!(found.marker, marker);

        let mut by_path = words("codescout start");
        by_path[0] = program.clone().into();
        let found = config(&by_path, marker.clone(), None).unwrap();
        assert_eq!(found.program, program);

        let named = words("codescout --client start start start");
        let found = config(&named, marker, path_var).unwrap();
        assert_eq!(found.command, words("--client start start"));
        assert_eq!(found.args, words("start"));
    }

    /// The server can still run in this process; a launcher without a program could not run it.
    #[test]
    fn a_program_that_is_not_found_needs_no_launcher() {
        let (dir, program, marker) = installed();
        assert!(config(&words("codescout start"), marker.clone(), None).is_none());
        std::fs::remove_file(&program).unwrap();
        let path_var = Some(dir.path().as_os_str());
        assert!(config(&words("codescout start"), marker.clone(), path_var).is_none());
        let mut by_path = words("codescout start");
        by_path[0] = program.into();
        assert!(config(&by_path, marker, None).is_none());
    }

    #[test]
    fn swaps_under_accepts_only_verified_clients() {
        for name in ["claude-code", "antigravity-client", "codex-mcp-client"] {
            assert!(swaps_under(Some(name)), "{name}");
        }
        assert!(!swaps_under(None));
        for name in ["", "other", "codex", "antigravity", "Claude-Code"] {
            assert!(!swaps_under(Some(name)), "{name}");
        }
    }

    #[test]
    fn ancestors_of_current_process_starts_with_parent_pid() {
        let chain = ancestors_of(std::process::id());
        let ppid = crate::platform::parent_pid();
        if ppid > 1 {
            assert_eq!(chain.first().copied(), Some(ppid));
        }
        assert!(!chain.contains(&0));
        assert!(!chain.contains(&1));
    }

    #[test]
    fn ancestors_with_stops_on_cycles_and_depth_bound() {
        // Normal chain terminating at pid 1.
        let normal = ancestors_with(10, |pid| match pid {
            10 => Some(20),
            20 => Some(30),
            30 => Some(1),
            _ => None,
        });
        assert_eq!(normal, vec![20, 30]);

        // Self-loop, 2-cycle back to start, and inner cycle all terminate without duplicating.
        assert_eq!(ancestors_with(10, |_| Some(10)), Vec::<u32>::new());
        let two_cycle = ancestors_with(10, |pid| match pid {
            10 => Some(20),
            20 => Some(10),
            _ => None,
        });
        assert_eq!(two_cycle, vec![20]);
        let inner_cycle = ancestors_with(10, |pid| match pid {
            10 => Some(20),
            20 => Some(30),
            30 => Some(20),
            _ => None,
        });
        assert_eq!(inner_cycle, vec![20, 30]);

        // Unbounded chain is truncated at MAX_ANCESTOR_DEPTH (64).
        let deep = ancestors_with(10, |pid| Some(pid + 1));
        assert_eq!(deep.len(), 64);
        assert_eq!(deep.first().copied(), Some(11));
        assert_eq!(deep.last().copied(), Some(74));
    }
}
