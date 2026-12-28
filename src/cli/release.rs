//! `codescout release`: names the installed build in the release marker, and tells a session's
//! launcher to take it.

#[cfg(unix)]
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::Path;

use anyhow::{bail, Context};
use clap::{Args, Subcommand};

use crate::cli::py::find_on_path;
#[cfg(unix)]
use crate::launcher;
use crate::launcher::marker;
use crate::tools::rendezvous;

#[derive(Debug, Args)]
pub struct ReleaseArgs {
    #[command(subcommand)]
    pub action: ReleaseAction,
}

#[derive(Debug, Subcommand)]
pub enum ReleaseAction {
    /// Mark the binary that runs this command as the installed release. Refused when it is not
    /// the `codescout` on the PATH.
    Mark {
        /// The commit the binary was built from (default: the one built into it)
        #[arg(long)]
        git_sha: Option<String>,
    },
    /// Tell this session's launcher to take the marked release after the call that runs now.
    Take {
        /// The session (default: CLAUDE_CODE_SESSION_ID, or ancestor launcher in Antigravity/Codex)
        #[arg(long)]
        session: Option<String>,
    },
}

const NO_LAUNCHER: &str = "this session has no launcher: type /mcp once";
const NO_LAUNCHER_ANCESTOR: &str = "this session has no launcher: restart the client once";

/// How `codescout release take` locates the launcher(s) to signal.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TakeTarget {
    /// Match slots whose `session` equals this id (`--session` or Claude Code).
    Session(String),
    /// Match the nearest ancestor process that owns a running launcher (Antigravity or Codex).
    Ancestors,
}

/// Harness environment variables inspected by `release take`.
#[derive(Debug, Default)]
struct TakeEnv {
    claude_session: Option<String>,
    antigravity_agent: Option<String>,
    codex_thread: Option<String>,
    codex_session: Option<String>,
}

impl TakeEnv {
    fn from_process() -> Self {
        Self {
            claude_session: std::env::var("CLAUDE_CODE_SESSION_ID").ok(),
            antigravity_agent: std::env::var("ANTIGRAVITY_AGENT").ok(),
            codex_thread: std::env::var("CODEX_THREAD_ID").ok(),
            codex_session: std::env::var("CODEX_SESSION_ID").ok(),
        }
    }
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.filter(|s| !s.is_empty())
}

/// Resolves whether `take` matches by session id or by ancestor process.
///
/// Explicit `--session` always wins. Otherwise Antigravity (`ANTIGRAVITY_AGENT=1`) and Codex
/// (`CODEX_THREAD_ID` / `CODEX_SESSION_ID`) outrank `CLAUDE_CODE_SESSION_ID`, because a shell
/// launched from a Claude terminal can inherit a stale Claude session id.
fn resolve_target(given: Option<String>, env: &TakeEnv) -> anyhow::Result<TakeTarget> {
    if let Some(session) = given {
        if session.is_empty() {
            bail!("not taken: no session id; set CLAUDE_CODE_SESSION_ID or pass --session");
        }
        return Ok(TakeTarget::Session(session));
    }
    if env.antigravity_agent.as_deref() == Some("1")
        || non_empty(env.codex_thread.as_deref()).is_some()
        || non_empty(env.codex_session.as_deref()).is_some()
    {
        return Ok(TakeTarget::Ancestors);
    }
    if let Some(session) = non_empty(env.claude_session.as_deref()) {
        return Ok(TakeTarget::Session(session.to_string()));
    }
    bail!("not taken: no session id; set CLAUDE_CODE_SESSION_ID or pass --session")
}

const PROGRAM: &str = if cfg!(windows) {
    "codescout.exe"
} else {
    "codescout"
};

pub fn run(args: ReleaseArgs) -> anyhow::Result<()> {
    match args.action {
        ReleaseAction::Mark { git_sha } => {
            let path = marker::default_path()
                .context("not marked: no state folder; set XDG_STATE_HOME or HOME")?;
            mark(&path, git_sha.as_deref())
        }
        ReleaseAction::Take { session } => {
            let target = resolve_target(session, &TakeEnv::from_process())?;
            match target {
                TakeTarget::Session(session) => {
                    let dir = rendezvous::default_servers_dir().context(NO_LAUNCHER)?;
                    take(&dir, &session)?;
                }
                TakeTarget::Ancestors => {
                    let dir = rendezvous::default_servers_dir().context(NO_LAUNCHER_ANCESTOR)?;
                    #[cfg(unix)]
                    let ancestors = launcher::ancestors_of(std::process::id());
                    #[cfg(not(unix))]
                    let ancestors: Vec<u32> = Vec::new();
                    take_by_ancestors(&dir, &ancestors)?;
                }
            }
            println!("told this session's launcher: it changes the server if the marked build is not the running one");
            Ok(())
        }
    }
}

fn mark(marker_path: &Path, git_sha: Option<&str>) -> anyhow::Result<()> {
    let running = std::env::current_exe()
        .and_then(|exe| exe.canonicalize())
        .context("not marked: cannot resolve the binary that runs this command")?;
    require_on_path(&running, std::env::var_os("PATH").as_deref())?;
    let git_sha = git_sha.unwrap_or(env!("CODESCOUT_GIT_SHA"));
    marker::write(marker_path, &running, git_sha)?;
    println!("marked {git_sha} as the installed release");
    Ok(())
}

/// Refuses unless `running`, a canonical path, is the file that `codescout` on `path_var`
/// resolves to.
fn require_on_path(running: &Path, path_var: Option<&OsStr>) -> anyhow::Result<()> {
    let Some(found) = find_on_path(path_var, &[PROGRAM]) else {
        bail!(
            "not marked: this command runs {}, and there is no `codescout` on the PATH",
            running.display()
        );
    };
    if found.canonicalize().ok().as_deref() != Some(running) {
        bail!(
            "not marked: this command runs {}, but `codescout` on the PATH is {}",
            running.display(),
            found.display()
        );
    }
    Ok(())
}

#[cfg(unix)]
fn read_slots(servers_dir: &Path) -> Vec<rendezvous::Entry> {
    std::fs::read_dir(servers_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|file| file.path().extension() == Some(OsStr::new("json")))
        .filter_map(|file| {
            let slot = std::fs::read(file.path()).ok()?;
            serde_json::from_slice::<rendezvous::Entry>(&slot).ok()
        })
        .collect()
}

#[cfg(unix)]
fn signal_launchers(launchers: BTreeSet<u32>, no_launcher: &str) -> anyhow::Result<Vec<u32>> {
    let told: Vec<u32> = launchers
        .into_iter()
        .filter(|&pid| launcher::tell_to_take(pid))
        .collect();
    if told.is_empty() {
        bail!("{no_launcher}")
    }
    Ok(told)
}

/// Sends `SIGUSR1` once to each launcher that runs a server of `session`, by the slots in
/// `servers_dir`, and gives their pids. Errs when there is none. It does not wait for the swap.
#[cfg(unix)]
fn take(servers_dir: &Path, session: &str) -> anyhow::Result<Vec<u32>> {
    let launchers: BTreeSet<u32> = read_slots(servers_dir)
        .into_iter()
        .filter(|slot| slot.session.as_deref() == Some(session))
        .filter_map(|slot| {
            slot.launcher
                .filter(|&launcher| launcher::runs_server(launcher, slot.pid))
        })
        .collect();
    signal_launchers(launchers, NO_LAUNCHER)
}

/// Sends `SIGUSR1` once to each live launcher owned by the nearest ancestor in `ancestors`
/// (ordered nearest-to-caller first). Stops at the first ancestor with a live launcher so a
/// client started inside another client's terminal never signals the outer launcher.
#[cfg(unix)]
fn take_by_ancestors(servers_dir: &Path, ancestors: &[u32]) -> anyhow::Result<Vec<u32>> {
    let slots = read_slots(servers_dir);
    for &ancestor in ancestors {
        if ancestor <= 1 {
            continue;
        }
        let launchers: BTreeSet<u32> = slots
            .iter()
            .filter_map(|slot| {
                let l = slot.launcher?;
                (l == ancestor || slot.ppid == ancestor)
                    .then_some(l)
                    .filter(|&l| launcher::runs_server(l, slot.pid))
            })
            .collect();
        if !launchers.is_empty() {
            return signal_launchers(launchers, NO_LAUNCHER_ANCESTOR);
        }
    }
    bail!(NO_LAUNCHER_ANCESTOR)
}

/// The launcher is for Unix only.
#[cfg(not(unix))]
fn take(_: &Path, _: &str) -> anyhow::Result<Vec<u32>> {
    bail!(NO_LAUNCHER)
}

/// The launcher is for Unix only.
#[cfg(not(unix))]
fn take_by_ancestors(_: &Path, _: &[u32]) -> anyhow::Result<Vec<u32>> {
    bail!(NO_LAUNCHER_ANCESTOR)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::Write;
    use std::os::unix::process::ExitStatusExt;
    use std::path::PathBuf;
    use std::process::{Child, Command};
    use std::time::{Duration, Instant};

    /// Run by a link to `sh` under the name of a program: the first argument, `start`, names the
    /// file that holds this. With `CHILD`, the arguments of one child, it starts that child.
    const SCRIPT: &str = r#"
if [ -n "$CHILD" ]; then
    words=$CHILD
    CHILD=
    [ "$TRAP" = 1 ] && trap ': >signalled' USR1
    ./codescout $words &
    echo $! >pid.tmp && mv pid.tmp pid
fi
while :; do sleep 0.05; done
"#;

    /// A process that looks like a launcher or does not, with one child.
    struct Fake {
        dir: tempfile::TempDir,
        parent: Child,
        child: u32,
    }

    impl Fake {
        /// `program words...` as the parent, `codescout child_words` as its child.
        fn new(program: &str, words: &[&str], child_words: &str, trap: bool) -> Self {
            let dir = tempfile::tempdir().unwrap();
            for name in ["codescout", program] {
                let link = dir.path().join(name);
                if !link.exists() {
                    std::os::unix::fs::symlink("/bin/sh", link).unwrap();
                }
            }
            // `sh` runs the file that its first operand names.
            for file in [words[0], child_words.split(' ').next().unwrap()] {
                std::fs::write(dir.path().join(file), SCRIPT).unwrap();
            }
            let parent = Command::new(dir.path().join(program))
                .args(words)
                .current_dir(dir.path())
                .env("CHILD", child_words)
                .env("TRAP", if trap { "1" } else { "0" })
                .spawn()
                .unwrap();
            // Owns the parent before anything can fail.
            let mut fake = Self {
                dir,
                parent,
                child: 0,
            };
            let pid_file = fake.dir.path().join("pid");
            wait_for(&pid_file);
            let pid = std::fs::read_to_string(pid_file).unwrap();
            fake.child = pid.trim().parse().unwrap();
            fake
        }

        fn launcher(trap: bool) -> Self {
            Self::new("codescout", &["start"], "start --launched-by 1", trap)
        }

        /// The signal that ended the parent, after a `SIGTERM`. A `SIGUSR1` that was sent before
        /// is delivered first, because it has the lower number.
        fn ended_by(mut self) -> Option<i32> {
            signal(self.parent.id(), libc::SIGTERM);
            self.parent.wait().unwrap().signal()
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = self.parent.kill();
            let _ = self.parent.wait();
            // 0, which names a whole process group, when there was no child yet.
            if self.child > 1 {
                signal(self.child, libc::SIGKILL);
            }
        }
    }

    fn signal(pid: u32, signal: libc::c_int) {
        // SAFETY: `kill` takes no pointer, and `pid` is a process that this test started.
        unsafe { libc::kill(pid as libc::pid_t, signal) };
    }

    fn wait_for(path: &Path) {
        let end = Instant::now() + Duration::from_secs(10);
        while !path.exists() {
            assert!(Instant::now() < end, "no {}", path.display());
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Writes the slot of the server `pid`, as a server under `launcher` publishes it.
    fn slot_with(dir: &Path, pid: u32, ppid: u32, session: Option<&str>, launcher: u32) {
        let mut file = std::fs::File::create(dir.join(format!("{pid}.json"))).unwrap();
        let session = match session {
            Some(s) => format!(r#""{s}""#),
            None => "null".to_string(),
        };
        write!(
            file,
            r#"{{"pid":{pid},"ppid":{ppid},"started_at":"2026-01-01T00:00:00Z","cwd":"/w","session":{session},"hook_at":null,"launcher":{launcher}}}"#
        )
        .unwrap();
    }

    fn slot(dir: &Path, pid: u32, session: &str, launcher: u32) {
        slot_with(dir, pid, 1, Some(session), launcher);
    }

    fn servers() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let servers = dir.path().join("servers");
        std::fs::create_dir(&servers).unwrap();
        (dir, servers)
    }

    #[test]
    fn take_signals_only_a_codescout_launcher_of_that_session() {
        // Each of these lacks one thing. None of them catches the signal, so it would end them.
        for (fake, why) in [
            (
                Fake::new("other", &["start"], "start --launched-by 1", false),
                "another program",
            ),
            (
                Fake::new("codescout", &["serve"], "start --launched-by 1", false),
                "not a start",
            ),
            (
                Fake::new(
                    "codescout",
                    &["start", "--launched-by", "1"],
                    "start --launched-by 1",
                    false,
                ),
                "a server, not a launcher",
            ),
            (
                Fake::new("codescout", &["start"], "mux", false),
                "its child is not a server under a launcher",
            ),
        ] {
            let (_dir, servers) = servers();
            slot(&servers, fake.child, "mine", fake.parent.id());
            let error = take(&servers, "mine").unwrap_err();
            assert_eq!(error.to_string(), NO_LAUNCHER, "{why}");
            assert_eq!(fake.ended_by(), Some(libc::SIGTERM), "{why}");
        }

        let (_dir, servers) = servers();
        let other_session = Fake::launcher(false);
        slot(
            &servers,
            other_session.child,
            "theirs",
            other_session.parent.id(),
        );
        // A slot whose server is gone, and whose launcher's pid another launcher has now.
        let reused = Fake::launcher(false);
        slot(&servers, other_session.child, "mine", reused.parent.id());
        let error = take(&servers, "mine").unwrap_err();
        assert_eq!(error.to_string(), NO_LAUNCHER);
        assert_eq!(reused.ended_by(), Some(libc::SIGTERM));

        // Two slots of the session name one launcher, as after a swap.
        let mine = Fake::launcher(true);
        slot(&servers, mine.child, "mine", mine.parent.id());
        std::fs::write(servers.join("ended.log"), "no slot\n").unwrap();
        std::fs::copy(
            servers.join(format!("{}.json", mine.child)),
            servers.join("2.json"),
        )
        .unwrap();
        assert_eq!(take(&servers, "mine").unwrap(), vec![mine.parent.id()]);
        wait_for(&mine.dir.path().join("signalled"));
        assert_eq!(other_session.ended_by(), Some(libc::SIGTERM));
    }

    #[test]
    fn take_resolves_target_by_harness_precedence() {
        let env =
            |cc: Option<&str>, agy: Option<&str>, ct: Option<&str>, cs: Option<&str>| TakeEnv {
                claude_session: cc.map(String::from),
                antigravity_agent: agy.map(String::from),
                codex_thread: ct.map(String::from),
                codex_session: cs.map(String::from),
            };
        let resolve = |arg: Option<&str>, e: TakeEnv| {
            resolve_target(arg.map(String::from), &e).map_err(|err| err.to_string())
        };

        // Explicit --session always wins, even inside Antigravity or Codex.
        assert_eq!(
            resolve(Some("a"), env(Some("b"), Some("1"), Some("t"), Some("s"))),
            Ok(TakeTarget::Session("a".into()))
        );
        // Claude Code alone uses session matching.
        assert_eq!(
            resolve(None, env(Some("b"), None, None, None)),
            Ok(TakeTarget::Session("b".into()))
        );
        // Antigravity and Codex outrank an inherited CLAUDE_CODE_SESSION_ID.
        for e in [
            env(Some("cc"), Some("1"), None, None),
            env(None, Some("1"), None, None),
            env(Some("cc"), None, Some("t1"), None),
            env(None, None, Some("t1"), None),
            env(Some("cc"), None, None, Some("s1")),
            env(None, None, None, Some("s1")),
        ] {
            assert_eq!(resolve(None, e), Ok(TakeTarget::Ancestors));
        }
        // ANTIGRAVITY_AGENT != "1" does not override Claude Code.
        assert_eq!(
            resolve(None, env(Some("cc"), Some("0"), None, None)),
            Ok(TakeTarget::Session("cc".into()))
        );
        // Empty or missing context fails clearly.
        for (arg, e) in [
            (None, env(None, None, None, None)),
            (None, env(Some(""), Some(""), Some(""), Some(""))),
            (Some(""), env(Some("cc"), Some("1"), None, None)),
        ] {
            assert_eq!(
                resolve(arg, e),
                Err(
                    "not taken: no session id; set CLAUDE_CODE_SESSION_ID or pass --session".into()
                )
            );
        }
    }

    #[test]
    fn take_by_ancestors_signals_only_the_nearest_matching_ancestor_launcher() {
        let (_dir, servers) = servers();
        let inner = Fake::launcher(true);
        let outer = Fake::launcher(false);
        let unrelated = Fake::launcher(false);
        // Inner client (pid 200) sits inside outer Claude client (pid 100); unrelated is pid 300.
        slot_with(&servers, inner.child, 200, None, inner.parent.id());
        slot_with(
            &servers,
            outer.child,
            100,
            Some("cc-outer"),
            outer.parent.id(),
        );
        slot_with(&servers, unrelated.child, 300, None, unrelated.parent.id());

        // Ancestor chain nearest-first: shell (250) -> inner client (200) -> outer client (100).
        // Must signal ONLY inner, never outer or unrelated.
        assert_eq!(
            take_by_ancestors(&servers, &[250, 200, 100]).unwrap(),
            vec![inner.parent.id()]
        );
        wait_for(&inner.dir.path().join("signalled"));
        assert_eq!(outer.ended_by(), Some(libc::SIGTERM));
        assert_eq!(unrelated.ended_by(), Some(libc::SIGTERM));
    }

    #[test]
    fn take_by_ancestors_matches_launcher_directly_and_ignores_pid_one_and_unmatched() {
        let (_dir, servers) = servers();
        let direct = Fake::launcher(true);
        let orphan = Fake::launcher(false);
        // A child running via codescout's own `run_command` has the launcher pid in its ancestors.
        slot_with(&servers, direct.child, 500, None, direct.parent.id());
        // A slot with ppid 1 must never match ancestor 1.
        slot_with(&servers, orphan.child, 1, None, orphan.parent.id());

        let err = take_by_ancestors(&servers, &[999, 1]).unwrap_err();
        assert_eq!(err.to_string(), NO_LAUNCHER_ANCESTOR);

        assert_eq!(
            take_by_ancestors(&servers, &[999, direct.parent.id(), 500]).unwrap(),
            vec![direct.parent.id()]
        );
        wait_for(&direct.dir.path().join("signalled"));
        assert_eq!(orphan.ended_by(), Some(libc::SIGTERM));
    }
}
