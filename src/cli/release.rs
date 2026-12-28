//! `codescout release`: names the installed build in the release marker, and tells a session's
//! launcher to take it.

#[cfg(unix)]
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;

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
const NO_LAUNCHER_ANCESTOR: &str = "no launcher found for this session (inside a sandbox or separate daemon, a launched server still takes the marked release once quiet; otherwise restart the client once)";
#[cfg(unix)]
const AMBIGUOUS_LAUNCHER: &str = "not taken: several sessions share this parent process, so each will take the marked release once quiet";

/// How `codescout release take` locates the launcher(s) to signal.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TakeTarget {
    /// Match slots whose `session` equals this id (`--session` or Claude Code).
    Session(String),
    /// Match the nearest ancestor process that owns a running launcher (Antigravity or Codex).
    /// `narrow_sessions` is used only to disambiguate when multiple live launchers share the same
    /// client parent pid, never to match an unrelated parent.
    Ancestors { narrow_sessions: Vec<String> },
}

/// Harness environment variables inspected by `release take`.
#[derive(Debug, Default)]
struct TakeEnv {
    claude_session: Option<String>,
    antigravity_agent: Option<String>,
    antigravity_conversation: Option<String>,
    codex_thread: Option<String>,
    codex_session: Option<String>,
}

impl TakeEnv {
    fn from_process() -> Self {
        Self {
            claude_session: std::env::var("CLAUDE_CODE_SESSION_ID").ok(),
            antigravity_agent: std::env::var("ANTIGRAVITY_AGENT").ok(),
            antigravity_conversation: std::env::var("ANTIGRAVITY_CONVERSATION_ID").ok(),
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
    if env.antigravity_agent.as_deref() == Some("1") {
        let narrow_sessions = non_empty(env.antigravity_conversation.as_deref())
            .map(str::to_string)
            .into_iter()
            .collect();
        return Ok(TakeTarget::Ancestors { narrow_sessions });
    }
    let codex_session = non_empty(env.codex_session.as_deref());
    let codex_thread = non_empty(env.codex_thread.as_deref());
    if codex_session.is_some() || codex_thread.is_some() {
        let mut narrow_sessions = Vec::new();
        for id in [codex_session, codex_thread].into_iter().flatten() {
            if !narrow_sessions.iter().any(|existing| existing == id) {
                narrow_sessions.push(id.to_string());
            }
        }
        return Ok(TakeTarget::Ancestors { narrow_sessions });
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
                TakeTarget::Ancestors { narrow_sessions } => {
                    let dir = rendezvous::default_servers_dir().context(NO_LAUNCHER_ANCESTOR)?;
                    #[cfg(unix)]
                    let ancestors = launcher::ancestors_of(std::process::id());
                    #[cfg(not(unix))]
                    let ancestors: Vec<u32> = Vec::new();
                    let cwd = std::env::current_dir().ok();
                    take_by_ancestors(&dir, &ancestors, cwd.as_deref(), &narrow_sessions)?;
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

/// Sends `SIGUSR1` once to the live launcher owned by the nearest ancestor in `ancestors`
/// (ordered nearest-to-caller first).
///
/// Walking stops at the nearest ancestor that owns a live launcher (so an inner harness with its
/// own launcher never signals an outer ancestor's launcher; if an inner harness has no launcher at
/// all, an outer ancestor that owns one can still be reached).
///
/// Direct launcher matches (`slot.launcher == Some(ancestor)`, e.g. MCP `run_command`) are
/// unambiguous 1:1. Client-parent matches (`slot.ppid == ancestor`, e.g. native shell tools) may
/// be shared across several sessions (such as a Codex app-server or shared `agy` daemon); when
/// more than one distinct launcher shares `ancestor`, narrowing tries `narrow_sessions` first and
/// then `cwd` (exact canonical match, else deepest enclosing `slot.cwd`), and signals none if
/// still ambiguous.
#[cfg(unix)]
fn take_by_ancestors(
    servers_dir: &Path,
    ancestors: &[u32],
    cwd: Option<&Path>,
    narrow_sessions: &[String],
) -> anyhow::Result<Vec<u32>> {
    let slots = read_slots(servers_dir);
    for &ancestor in ancestors {
        if ancestor <= 1 {
            continue;
        }
        // Direct launcher ancestor (MCP `run_command` path): unambiguous 1:1.
        let direct: BTreeSet<u32> = slots
            .iter()
            .filter_map(|slot| {
                let l = slot.launcher?;
                (l == ancestor && launcher::runs_server(l, slot.pid)).then_some(l)
            })
            .collect();
        if !direct.is_empty() {
            return signal_launchers(direct, NO_LAUNCHER_ANCESTOR);
        }

        // Client-parent ancestor (native shell path): may be shared by sibling sessions.
        let matched: Vec<(&rendezvous::Entry, u32)> = slots
            .iter()
            .filter_map(|slot| {
                let l = slot.launcher?;
                (slot.ppid == ancestor && launcher::runs_server(l, slot.pid)).then_some((slot, l))
            })
            .collect();
        if matched.is_empty() {
            continue;
        }

        let all_launchers: BTreeSet<u32> = matched.iter().map(|&(_, l)| l).collect();
        if all_launchers.len() == 1 {
            return signal_launchers(all_launchers, NO_LAUNCHER_ANCESTOR);
        }

        if let Some(one) =
            narrow_by_session(&matched, narrow_sessions).or_else(|| narrow_by_cwd(&matched, cwd))
        {
            return signal_launchers(BTreeSet::from([one]), NO_LAUNCHER_ANCESTOR);
        }

        bail!(AMBIGUOUS_LAUNCHER);
    }
    bail!(NO_LAUNCHER_ANCESTOR)
}

#[cfg(unix)]
fn narrow_by_session(matched: &[(&rendezvous::Entry, u32)], sessions: &[String]) -> Option<u32> {
    if sessions.is_empty() {
        return None;
    }
    let narrowed: BTreeSet<u32> = matched
        .iter()
        .filter_map(|&(slot, l)| {
            let sid = slot.session.as_deref()?;
            sessions.iter().any(|s| s == sid).then_some(l)
        })
        .collect();
    (narrowed.len() == 1).then(|| *narrowed.iter().next().unwrap())
}

#[cfg(unix)]
fn canonical_or_raw(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(unix)]
fn narrow_by_cwd(matched: &[(&rendezvous::Entry, u32)], cwd: Option<&Path>) -> Option<u32> {
    let caller = canonical_or_raw(cwd?);
    let candidates: Vec<(PathBuf, u32)> = matched
        .iter()
        .map(|&(slot, l)| (canonical_or_raw(Path::new(&slot.cwd)), l))
        .collect();

    // Exact canonical cwd match first.
    let exact: BTreeSet<u32> = candidates
        .iter()
        .filter_map(|(slot_cwd, l)| (*slot_cwd == caller).then_some(*l))
        .collect();
    if exact.len() == 1 {
        return exact.into_iter().next();
    }
    if exact.len() > 1 {
        return None;
    }

    // Otherwise, caller cwd inside slot.cwd; prefer the deepest enclosing slot.cwd.
    let enclosing: Vec<(usize, u32)> = candidates
        .iter()
        .filter_map(|(slot_cwd, l)| {
            caller
                .starts_with(slot_cwd)
                .then_some((slot_cwd.components().count(), *l))
        })
        .collect();
    let deepest = enclosing.iter().map(|&(depth, _)| depth).max()?;
    let narrowed: BTreeSet<u32> = enclosing
        .into_iter()
        .filter_map(|(depth, l)| (depth == deepest).then_some(l))
        .collect();
    (narrowed.len() == 1).then(|| *narrowed.iter().next().unwrap())
}

/// The launcher is for Unix only.
#[cfg(not(unix))]
fn take(_: &Path, _: &str) -> anyhow::Result<Vec<u32>> {
    bail!(NO_LAUNCHER)
}

/// The launcher is for Unix only.
#[cfg(not(unix))]
fn take_by_ancestors(
    _: &Path,
    _: &[u32],
    _: Option<&Path>,
    _: &[String],
) -> anyhow::Result<Vec<u32>> {
    bail!(NO_LAUNCHER_ANCESTOR)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::Write;
    use std::os::unix::process::ExitStatusExt;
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
    fn slot_full(dir: &Path, pid: u32, ppid: u32, cwd: &str, session: Option<&str>, launcher: u32) {
        let mut file = std::fs::File::create(dir.join(format!("{pid}.json"))).unwrap();
        let session = match session {
            Some(s) => format!(r#""{s}""#),
            None => "null".to_string(),
        };
        write!(
            file,
            r#"{{"pid":{pid},"ppid":{ppid},"started_at":"2026-01-01T00:00:00Z","cwd":"{cwd}","session":{session},"hook_at":null,"launcher":{launcher}}}"#
        )
        .unwrap();
    }

    fn slot_with(dir: &Path, pid: u32, ppid: u32, session: Option<&str>, launcher: u32) {
        slot_full(dir, pid, ppid, "/w", session, launcher);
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
        let env = |cc: Option<&str>,
                   agy: Option<&str>,
                   agy_conv: Option<&str>,
                   ct: Option<&str>,
                   cs: Option<&str>| TakeEnv {
            claude_session: cc.map(String::from),
            antigravity_agent: agy.map(String::from),
            antigravity_conversation: agy_conv.map(String::from),
            codex_thread: ct.map(String::from),
            codex_session: cs.map(String::from),
        };
        let resolve = |arg: Option<&str>, e: TakeEnv| {
            resolve_target(arg.map(String::from), &e).map_err(|err| err.to_string())
        };
        let anc = |ids: &[&str]| {
            Ok(TakeTarget::Ancestors {
                narrow_sessions: ids.iter().map(|s| (*s).to_string()).collect(),
            })
        };

        // Explicit --session always wins, even inside Antigravity or Codex.
        assert_eq!(
            resolve(
                Some("a"),
                env(Some("b"), Some("1"), Some("ag"), Some("t"), Some("s"))
            ),
            Ok(TakeTarget::Session("a".into()))
        );
        // Claude Code alone uses session matching.
        assert_eq!(
            resolve(None, env(Some("b"), None, None, None, None)),
            Ok(TakeTarget::Session("b".into()))
        );
        // Antigravity and Codex outrank an inherited CLAUDE_CODE_SESSION_ID.
        assert_eq!(
            resolve(None, env(Some("cc"), Some("1"), Some("ag1"), None, None)),
            anc(&["ag1"])
        );
        assert_eq!(
            resolve(None, env(None, Some("1"), None, None, None)),
            anc(&[])
        );
        assert_eq!(
            resolve(None, env(Some("cc"), None, None, Some("t1"), None)),
            anc(&["t1"])
        );
        assert_eq!(
            resolve(None, env(None, None, None, Some("t1"), Some("s1"))),
            anc(&["s1", "t1"])
        );
        assert_eq!(
            resolve(
                None,
                env(Some("cc"), None, None, Some("same"), Some("same"))
            ),
            anc(&["same"])
        );
        // ANTIGRAVITY_AGENT != "1" does not override Claude Code.
        assert_eq!(
            resolve(None, env(Some("cc"), Some("0"), Some("ag1"), None, None)),
            Ok(TakeTarget::Session("cc".into()))
        );
        // Empty or missing context fails clearly.
        for (arg, e) in [
            (None, env(None, None, None, None, None)),
            (None, env(Some(""), Some(""), Some(""), Some(""), Some(""))),
            (Some(""), env(Some("cc"), Some("1"), None, None, None)),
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
            take_by_ancestors(&servers, &[250, 200, 100], None, &[]).unwrap(),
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
        let sibling = Fake::launcher(false);
        let orphan = Fake::launcher(false);
        // Even when sibling launchers share the same client ppid (500), direct match on the
        // launcher pid (MCP `run_command`) is unambiguous and signals ONLY `direct`.
        slot_with(&servers, direct.child, 500, None, direct.parent.id());
        slot_with(&servers, sibling.child, 500, None, sibling.parent.id());
        // A slot with ppid 1 must never match ancestor 1.
        slot_with(&servers, orphan.child, 1, None, orphan.parent.id());

        let err = take_by_ancestors(&servers, &[999, 1], None, &[]).unwrap_err();
        assert_eq!(err.to_string(), NO_LAUNCHER_ANCESTOR);

        assert_eq!(
            take_by_ancestors(&servers, &[999, direct.parent.id(), 500], None, &[]).unwrap(),
            vec![direct.parent.id()]
        );
        wait_for(&direct.dir.path().join("signalled"));
        assert_eq!(sibling.ended_by(), Some(libc::SIGTERM));
        assert_eq!(orphan.ended_by(), Some(libc::SIGTERM));
    }

    #[test]
    fn take_by_ancestors_narrows_shared_parent_by_cwd_and_refuses_when_ambiguous() {
        let (root, servers) = servers();
        let repo_a = root.path().join("repo-a");
        let repo_a_sub = repo_a.join("src");
        let repo_b = root.path().join("repo-b");
        std::fs::create_dir_all(&repo_a_sub).unwrap();
        std::fs::create_dir_all(&repo_b).unwrap();

        // Two launchers under one shared parent pid (777) in different checkouts.
        let a = Fake::launcher(true);
        let b = Fake::launcher(false);
        slot_full(
            &servers,
            a.child,
            777,
            repo_a.to_str().unwrap(),
            None,
            a.parent.id(),
        );
        slot_full(
            &servers,
            b.child,
            777,
            repo_b.to_str().unwrap(),
            None,
            b.parent.id(),
        );

        // Caller inside repo_a/src narrows cleanly to `a` and does not touch `b`.
        assert_eq!(
            take_by_ancestors(&servers, &[888, 777], Some(&repo_a_sub), &[]).unwrap(),
            vec![a.parent.id()]
        );
        wait_for(&a.dir.path().join("signalled"));
        assert_eq!(b.ended_by(), Some(libc::SIGTERM));

        // Two launchers under one shared parent pid (778) in the SAME checkout -> ambiguous:
        // must signal 0 launchers and bail with AMBIGUOUS_LAUNCHER.
        let c1 = Fake::launcher(false);
        let c2 = Fake::launcher(false);
        slot_full(
            &servers,
            c1.child,
            778,
            repo_a.to_str().unwrap(),
            None,
            c1.parent.id(),
        );
        slot_full(
            &servers,
            c2.child,
            778,
            repo_a.to_str().unwrap(),
            None,
            c2.parent.id(),
        );
        let err = take_by_ancestors(&servers, &[888, 778], Some(&repo_a), &[]).unwrap_err();
        assert_eq!(err.to_string(), AMBIGUOUS_LAUNCHER);
        assert_eq!(c1.ended_by(), Some(libc::SIGTERM));
        assert_eq!(c2.ended_by(), Some(libc::SIGTERM));
    }

    #[test]
    fn take_by_ancestors_narrows_shared_parent_by_session_id_before_cwd() {
        let (root, servers) = servers();
        let repo = root.path().join("shared-repo");
        std::fs::create_dir_all(&repo).unwrap();
        let s1 = Fake::launcher(true);
        let s2 = Fake::launcher(false);
        slot_full(
            &servers,
            s1.child,
            779,
            repo.to_str().unwrap(),
            Some("conv-1"),
            s1.parent.id(),
        );
        slot_full(
            &servers,
            s2.child,
            779,
            repo.to_str().unwrap(),
            Some("conv-2"),
            s2.parent.id(),
        );

        assert_eq!(
            take_by_ancestors(&servers, &[779], Some(&repo), &["conv-1".into()]).unwrap(),
            vec![s1.parent.id()]
        );
        wait_for(&s1.dir.path().join("signalled"));
        assert_eq!(s2.ended_by(), Some(libc::SIGTERM));
    }

    #[test]
    fn take_by_ancestors_end_to_end_with_real_process_ancestors() {
        let (_dir, servers) = servers();
        let live = Fake::launcher(true);
        let client_pid = std::process::id();
        slot_with(&servers, live.child, client_pid, None, live.parent.id());

        // Spawn a real sibling shell under this test process (simulating a native shell tool
        // sharing the client parent pid with the launcher).
        let mut sibling_shell = Command::new("/bin/sh")
            .args(["-c", "sleep 30"])
            .spawn()
            .unwrap();
        let shell_ancestors = launcher::ancestors_of(sibling_shell.id());
        let _ = sibling_shell.kill();
        let _ = sibling_shell.wait();

        assert_eq!(shell_ancestors.first().copied(), Some(client_pid));
        assert_eq!(
            take_by_ancestors(&servers, &shell_ancestors, None, &[]).unwrap(),
            vec![live.parent.id()]
        );
        wait_for(&live.dir.path().join("signalled"));

        // Direct path: real ancestors of the server child start with the launcher pid.
        let child_ancestors = launcher::ancestors_of(live.child);
        assert_eq!(child_ancestors.first().copied(), Some(live.parent.id()));
        assert_eq!(
            take_by_ancestors(&servers, &child_ancestors, None, &[]).unwrap(),
            vec![live.parent.id()]
        );
    }
}
