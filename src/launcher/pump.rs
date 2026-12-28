//! The process side of the launcher: it holds the client's pipes, runs the server
//! as its child and changes over to a new release between two requests.
//!
//! One thread and one `poll` loop. A step of the loop reads what the client, the
//! signals and the children sent, takes up the children that ended, looks at the
//! times, and only then decides on a swap; so no line of the client is read
//! between a yes to `swapReady` and the change-over. A write to the client or to a
//! child cannot block the loop: each reader has a queue, and the loop goes on
//! reading while a queue is not empty. A message on stderr has no queue: `tell`
//! drops it when stderr does not take it at once.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::path::PathBuf;
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use super::marker::{self, Marker};
use super::router::{Out, Ready, Router, To};
use super::took_over::{Moved, TookOver};
use crate::tools::rendezvous;

/// What the launcher runs, and when it may change over.
#[derive(Debug, Clone)]
pub struct Config {
    /// Started for each child. Symlinks are not resolved: they lead to the installed build.
    pub program: PathBuf,
    /// The words up to `start`. The launcher's own options come right after them.
    pub command: Vec<OsString>,
    /// The arguments of `start`, unchanged.
    pub args: Vec<OsString>,
    pub client_pid: u32,
    /// The release marker.
    pub marker: PathBuf,
    /// The folder of the servers' slots, where the launcher reads what a dead one left.
    pub slots: PathBuf,
    pub times: Times,
    /// How many deaths within `Times::restart_window` are followed by a restart.
    pub restarts: u32,
}

#[derive(Debug, Clone)]
pub struct Times {
    /// Between two looks at the marker.
    pub look: Duration,
    /// Without a tool call before a swap.
    pub quiet: Duration,
    /// For a new child, until it has listed its tools; and for one that takes over after a death,
    /// until it has answered the word about it.
    pub start_limit: Duration,
    /// How long the old child stays after a swap.
    pub keep_old: Duration,
    /// Before a build that failed is tried once more.
    pub retry: Duration,
    /// See [`Config::restarts`].
    pub restart_window: Duration,
    /// How long a request to take the release now holds.
    pub take_lapse: Duration,
}

impl Default for Times {
    fn default() -> Self {
        Self {
            look: Duration::from_secs(30),
            quiet: Duration::from_secs(120),
            start_limit: Duration::from_secs(60),
            keep_old: Duration::from_secs(60),
            retry: Duration::from_secs(600),
            restart_window: Duration::from_secs(600),
            take_lapse: Duration::from_secs(600),
        }
    }
}

/// How long a child may take to end after it was told to; then it is killed.
const STOP_WAIT: Duration = Duration::from_secs(25);
/// How long a child that got a stop signal keeps its stdin. A server that sees the end of its
/// stdin first records that as the reason of its exit, and not the signal.
const SIGNAL_WAIT: Duration = Duration::from_secs(2);
/// Between two looks at the children. The end of a child is seen at once by the end of its
/// stdout, but not while a process that it started holds that pipe open.
const TICK: Duration = Duration::from_secs(1);
/// The same, for a child whose pipe is closed: its end is near.
const SHORT_TICK: Duration = Duration::from_millis(20);
/// Before a restart that could not start its program is tried again.
const RESTART_PAUSE: Duration = Duration::from_secs(1);
/// One build is started at most this often after failures.
const TRIES: u32 = 2;
const CHUNK: usize = 1 << 16;
/// More than a pipe holds: what a dead child left is read whole, and a process that it
/// started and that still writes cannot keep the loop there.
const LEFT_IN_PIPE: usize = 1 << 20;
const SESSION: &str = "CLAUDE_CODE_SESSION_ID";

/// Runs until the client closes, a stop signal comes, or the server ends on its own with
/// code 0. Gives the exit code.
///
/// `wake` carries one byte per signal, its number: `SIGTERM`, `SIGHUP` and `SIGINT` stop, and each
/// child gets the same signal; `SIGUSR1` takes the release now. Its write end, which the caller
/// keeps, must be close-on-exec, or each child holds it too.
pub fn run(cfg: Config, client_in: OwnedFd, client_out: OwnedFd, wake: OwnedFd) -> i32 {
    match Pump::new(cfg, client_in, client_out, wake) {
        Ok(pump) => pump.serve(),
        Err(error) => {
            tell(&format!("cannot start the server: {error}"));
            1
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Serves the client.
    Current,
    /// Is being greeted.
    Next,
    /// Listed its tools and is still the build that was started; waits for the moment.
    Proven,
    /// Served before the last swap and can take over again.
    Old,
    /// Takes over after a death: it was told, and gets the client's lines once it has answered.
    Taking,
    /// Was told to end. Nothing of it is read as MCP.
    Leaving,
}

struct Child {
    process: std::process::Child,
    role: Role,
    /// Hash of the program right before the start. `None` when it could not be read.
    build: Option<String>,
    /// The session id that it was started with, when the launcher gave one.
    session: Option<String>,
    to: Writer,
    from: Option<File>,
    lines: Lines,
    /// `Next`: the greeting must be done by then. `Old`: it stays until then. `Taking`: it serves
    /// from then on without its answer.
    until: Instant,
    /// What this child was told of the default project (and its workspace, if a member) and did
    /// not take in, so that its slot does not say it either.
    not_taken: Option<(Moved, Option<String>)>,
    /// When it loses its stdin, after a stop signal.
    close_at: Option<Instant>,
    kill_at: Option<Instant>,
}

impl Child {
    /// A lasting break of a pipe that the launcher did not close: the child can no longer
    /// serve. It gets the time of a normal end.
    fn broke(&mut self, kill_at: Instant) {
        self.to.drop_now();
        self.kill_by(kill_at);
    }

    fn kill_by(&mut self, at: Instant) {
        self.kill_at = Some(self.kill_at.map_or(at, |now| now.min(at)));
    }

    fn signal(&self, signal: libc::c_int) {
        // SAFETY: the process was not waited for yet, so the pid is still this child's.
        unsafe { libc::kill(self.process.id() as libc::pid_t, signal) };
    }

    /// Tells it to end by closing its stdin.
    fn leave(&mut self, now: Instant, wait: Duration) {
        self.role = Role::Leaving;
        self.to.close();
        self.kill_by(now + wait);
    }

    fn can_serve(&self) -> bool {
        self.to.is_open() && self.from.is_some()
    }

    /// The whole lines of one read, and whether the pipe can give more.
    fn read(&mut self) -> (Vec<Vec<u8>>, Got) {
        let Some(from) = &self.from else {
            return (Vec::new(), Got::End);
        };
        let mut chunk = [0; CHUNK];
        let got = read_some(from, &mut chunk);
        let lines = match got {
            Got::Bytes(count) => self.lines.feed(&chunk[..count]),
            Got::Nothing => Vec::new(),
            Got::End => {
                self.from = None;
                Vec::new()
            }
        };
        (lines, got)
    }
}

/// The restarts and swaps of one build that failed.
struct Failures {
    build: String,
    count: u32,
    again_at: Instant,
}

/// The launcher is ending: it only waits for its children.
struct End {
    /// `None`: the code of the current child, once it ended.
    code: Option<i32>,
    by: Instant,
}

/// What one entry of a `poll` is about. The number is a place in `Pump::children`.
#[derive(Clone, Copy)]
enum Source {
    Wake,
    ClientIn,
    ChildOut(usize),
    /// A reader takes more. Each step writes all the queues, so it does not matter which one.
    Queue,
}

struct Pump {
    cfg: Config,
    stop_wait: Duration,
    signal_wait: Duration,
    router: Router,
    /// `None` when the client closed it.
    client_in: Option<File>,
    client_lines: Lines,
    client_out: Writer,
    wake: Option<File>,
    /// In the order of their starts. A place in it holds for one step of the loop, up to
    /// [`Pump::collect_ended`].
    children: Vec<Child>,
    /// The client's lines while no child is current.
    held: VecDeque<Vec<u8>>,
    /// The session id of the last yes.
    session: Option<String>,

    marker: Option<Marker>,
    /// A marker whose build is not the installed one.
    not_installed: Option<Marker>,
    failures: Option<Failures>,
    look_at: Instant,
    /// The current child said no since the last look.
    refused: bool,
    /// The client said something since the current child was asked.
    client_spoke: bool,
    take_until: Option<Instant>,

    calls_seen: u64,
    call_open: bool,
    /// When the last tool call came or was answered, whichever is later.
    last_call: Instant,

    deaths: Vec<Instant>,
    /// What the next child that takes over is told. From the last death of a current child.
    word: TookOver,
    restart_at: Option<Instant>,
    end: Option<End>,
}

impl Pump {
    fn new(
        cfg: Config,
        client_in: OwnedFd,
        client_out: OwnedFd,
        wake: OwnedFd,
    ) -> std::io::Result<Self> {
        for fd in [&client_in, &client_out, &wake] {
            close_on_exec(fd.as_raw_fd())?;
        }
        let now = Instant::now();
        let mut pump = Self {
            stop_wait: STOP_WAIT,
            signal_wait: SIGNAL_WAIT,
            router: Router::new(),
            client_in: Some(File::from(client_in)),
            client_lines: Lines::default(),
            client_out: Writer::new(File::from(client_out))?,
            wake: Some(File::from(wake)),
            children: Vec::new(),
            held: VecDeque::new(),
            session: None,
            marker: None,
            not_installed: None,
            failures: None,
            look_at: now + cfg.times.look,
            refused: false,
            client_spoke: false,
            take_until: None,
            calls_seen: 0,
            call_open: false,
            last_call: now,
            deaths: Vec::new(),
            word: TookOver {
                died_at: chrono::Utc::now().timestamp(),
                served_before: false,
                moved: Some(Moved::NotKnown),
                moved_workspace: None,
            },
            restart_at: None,
            end: None,
            cfg,
        };
        let build = pump.installed_build();
        pump.start(Role::Current, build, now)?;
        Ok(pump)
    }

    fn serve(mut self) -> i32 {
        let mut now = Instant::now();
        loop {
            let ready = self.wait(now);
            now = Instant::now();
            for source in ready {
                match source {
                    Source::Wake => self.read_wake(now),
                    Source::ClientIn => self.read_client(now),
                    Source::ChildOut(at) => self.read_child(at, now),
                    Source::Queue => {}
                }
            }
            self.collect_ended(now);
            self.keep_times(now);
            self.note_calls(now);
            self.consider_a_swap(now);
            self.write_all(now);
            if let Some(end) = &self.end {
                let written = self.client_out.is_empty() || now >= end.by;
                // A killed child that the system does not let go is not waited for.
                let gone = self.children.is_empty() || now >= end.by + TICK;
                if written && gone {
                    return end.code.unwrap_or(1);
                }
            }
        }
    }

    // ---- Reading and writing ----

    /// Waits for the next thing to do and gives what is ready, the client before the children.
    fn wait(&self, now: Instant) -> Vec<Source> {
        let mut sources = Vec::new();
        let mut polled = Vec::new();
        let mut add = |source, file: Option<&File>, events| {
            if let Some(file) = file {
                sources.push(source);
                polled.push(libc::pollfd {
                    fd: file.as_raw_fd(),
                    events,
                    revents: 0,
                });
            }
        };
        add(Source::Wake, self.wake.as_ref(), libc::POLLIN);
        if self.end.is_none() {
            add(Source::ClientIn, self.client_in.as_ref(), libc::POLLIN);
        }
        add(Source::Queue, self.client_out.waiting(), libc::POLLOUT);
        for (at, child) in self.children.iter().enumerate() {
            add(Source::ChildOut(at), child.from.as_ref(), libc::POLLIN);
            add(Source::Queue, child.to.waiting(), libc::POLLOUT);
        }
        // Rounded up: a wait that ends too early would spin.
        let millis = self.next_time(now).as_millis() + 1;
        // SAFETY: the pointer and the length are those of `polled`, which nothing else uses
        // during the call.
        let count = unsafe {
            libc::poll(
                polled.as_mut_ptr(),
                polled.len() as libc::nfds_t,
                millis as libc::c_int,
            )
        };
        if count <= 0 {
            // The time is over, or a signal came: the step looks at the times.
            return Vec::new();
        }
        // An error or a hang-up is read too: the read gives what is left, then the end.
        let ready = polled.iter().map(|polled| polled.revents != 0);
        sources
            .into_iter()
            .zip(ready)
            .filter_map(|(source, ready)| ready.then_some(source))
            .collect()
    }

    /// How long nothing is due after the step at `now`. What was due then is done, or waits
    /// for something else than time.
    fn next_time(&self, now: Instant) -> Duration {
        let mut times = vec![self.look_at, self.last_call + self.cfg.times.quiet];
        times.extend(self.restart_at);
        times.extend(self.failures.as_ref().map(|failures| failures.again_at));
        times.extend(self.end.as_ref().map(|end| end.by));
        for child in &self.children {
            times.push(child.until);
            times.extend(child.close_at);
            times.extend(child.kill_at);
        }
        let closed = self.children.iter().any(|child| child.from.is_none());
        let tick = if closed { SHORT_TICK } else { TICK };
        let next = times.into_iter().filter(|time| *time > now).min();
        next.map_or(tick, |time| {
            time.saturating_duration_since(Instant::now()).min(tick)
        })
    }

    fn read_wake(&mut self, now: Instant) {
        let Some(wake) = &self.wake else { return };
        let mut bytes = [0; 64];
        match read_some(wake, &mut bytes) {
            Got::Bytes(count) => {
                for byte in &bytes[..count] {
                    match libc::c_int::from(*byte) {
                        signal @ (libc::SIGTERM | libc::SIGHUP | libc::SIGINT) => {
                            self.stop(signal, now);
                        }
                        libc::SIGUSR1 => {
                            self.take_until = Some(now + self.cfg.times.take_lapse);
                            self.look(now);
                        }
                        _ => {}
                    }
                }
            }
            Got::Nothing => {}
            Got::End => self.wake = None,
        }
    }

    fn read_client(&mut self, now: Instant) {
        let Some(client) = &self.client_in else {
            return;
        };
        let mut chunk = [0; CHUNK];
        match read_some(client, &mut chunk) {
            Got::Bytes(count) => {
                for line in self.client_lines.feed(&chunk[..count]) {
                    self.take_client_line(line);
                }
            }
            Got::Nothing => {}
            Got::End => {
                self.client_in = None;
                let rest = self.client_lines.rest();
                if !rest.is_empty() {
                    self.take_client_line(rest);
                }
                self.finish(None, now);
            }
        }
    }

    fn take_client_line(&mut self, line: Vec<u8>) {
        if self.at(Role::Current).is_none() {
            self.held.push_back(line);
            return;
        }
        self.client_spoke = true;
        let out = self.router.from_client(line);
        self.send(out);
    }

    fn read_child(&mut self, at: usize, now: Instant) {
        let (lines, got) = self.children[at].read();
        self.take_child_lines(self.children[at].role, lines);
        if matches!(got, Got::End) {
            self.children[at].broke(now + self.stop_wait);
        }
    }

    fn take_child_lines(&mut self, role: Role, lines: Vec<Vec<u8>>) {
        for line in lines {
            let out = match role {
                Role::Current => self.router.from_current(line),
                Role::Next | Role::Proven => self.router.from_next(line),
                Role::Taking => {
                    self.router.from_taking(&line);
                    continue;
                }
                Role::Old | Role::Leaving => return,
            };
            self.send(out);
        }
    }

    /// Puts each line into the queue of its reader.
    fn send(&mut self, out: Vec<Out>) {
        for Out { to, line } in out {
            let child = match to {
                To::Client => {
                    self.client_out.queue(&line);
                    continue;
                }
                To::Current => self.at(Role::Current),
                To::Next => self.at(Role::Next),
                To::Taking => self.at(Role::Taking),
            };
            if let Some(at) = child {
                self.children[at].to.queue(&line);
            }
        }
    }

    /// Writes what the readers take now.
    fn write_all(&mut self, now: Instant) {
        let kill_at = now + self.stop_wait;
        for child in &mut self.children {
            if child.to.write().is_err() {
                child.broke(kill_at);
            }
        }
        if self.client_out.write().is_err() {
            // The client no longer reads.
            self.client_out.drop_now();
            self.finish(None, now);
        }
    }

    // ---- Children ----

    fn at(&self, role: Role) -> Option<usize> {
        self.children.iter().position(|child| child.role == role)
    }

    fn installed_build(&self) -> Option<String> {
        marker::sha256_of(&self.cfg.program).ok()
    }

    /// Only Claude Code uses `CLAUDE_CODE_SESSION_ID` for child-session continuity; never inject
    /// it into Antigravity or Codex children.
    fn passes_claude_session(&self) -> bool {
        self.router.client_name() == Some("claude-code")
    }

    /// Starts one child of the installed `build`.
    fn start(&mut self, role: Role, build: Option<String>, now: Instant) -> std::io::Result<()> {
        let mut command = Command::new(&self.cfg.program);
        command
            .args(&self.cfg.command)
            .arg("--launched-by")
            .arg(self.cfg.client_pid.to_string());
        if role == Role::Next {
            let seconds = chrono::Utc::now().timestamp();
            command.arg("--swapped-at").arg(seconds.to_string());
        }
        command
            .args(&self.cfg.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        let session = self
            .passes_claude_session()
            .then(|| self.session.clone())
            .flatten();
        if let Some(session) = &session {
            command.env(SESSION, session);
        }
        let mut process = command.spawn()?;
        let (Some(to), Some(from)) = (process.stdin.take(), process.stdout.take()) else {
            unreachable!("both are piped");
        };
        let from = File::from(OwnedFd::from(from));
        let to = Writer::new(File::from(OwnedFd::from(to)));
        let to = match non_blocking(from.as_raw_fd()).and(to) {
            Ok(to) => to,
            Err(error) => {
                let _ = process.kill();
                let _ = process.wait();
                return Err(error);
            }
        };
        self.children.push(Child {
            process,
            role,
            build,
            session,
            to,
            from: Some(from),
            lines: Lines::default(),
            until: now + self.cfg.times.start_limit,
            not_taken: None,
            close_at: None,
            kill_at: None,
        });
        Ok(())
    }

    /// Takes out each child that ended, with all that it wrote before.
    fn collect_ended(&mut self, now: Instant) {
        let mut ended = Vec::new();
        let mut at = 0;
        while at < self.children.len() {
            if self.children[at].role == Role::Current {
                if !has_ended(&self.children[at].process) {
                    at += 1;
                    continue;
                }
                // Before the process is collected: until then no server removes its slot.
                self.read_slot(at);
            }
            let code = match self.children[at].process.try_wait() {
                Ok(None) => {
                    at += 1;
                    continue;
                }
                Ok(Some(status)) => code_of(status),
                // It ended and the system kept no status.
                Err(_) => 1,
            };
            self.read_rest(at);
            ended.push((self.children.remove(at), code));
        }
        for (child, code) in ended {
            match child.role {
                Role::Current => self.current_ended(child.build, code, now),
                Role::Next | Role::Proven => self.next_failed(child.build, code, now),
                Role::Taking => match &mut self.end {
                    Some(end) => {
                        end.code.get_or_insert(code);
                    }
                    None => self.died(code, now),
                },
                Role::Old | Role::Leaving => {}
            }
        }
    }

    /// Reads what a dead child left in its pipe. Its end of file may never come: a process
    /// that it started can hold the pipe open.
    fn read_rest(&mut self, at: usize) {
        let role = self.children[at].role;
        let mut count = 0;
        while count < LEFT_IN_PIPE {
            let (lines, got) = self.children[at].read();
            self.take_child_lines(role, lines);
            match got {
                Got::Bytes(more) => count += more,
                Got::Nothing | Got::End => return,
            }
        }
    }

    /// Takes from the slot of the current child, which has ended, what the next one must know.
    fn read_slot(&mut self, at: usize) {
        let child = &self.children[at];
        let left = rendezvous::left_by(&self.cfg.slots, child.process.id());
        let (session, moved, moved_workspace) = match left {
            Some(left) => {
                let (moved, workspace) = match left.moved {
                    Some(moved) => (Some(moved), left.moved_workspace),
                    None => match &child.not_taken {
                        Some((moved, workspace)) => (Some(moved.clone()), workspace.clone()),
                        None => (None, None),
                    },
                };
                (left.session, moved, workspace)
            }
            None => (None, Some(Moved::NotKnown), None),
        };
        self.word = TookOver {
            died_at: chrono::Utc::now().timestamp(),
            served_before: false,
            moved,
            moved_workspace,
        };
        if self.passes_claude_session() && session.is_some() {
            self.session = session;
        }
    }

    fn current_ended(&mut self, build: Option<String>, code: i32, now: Instant) {
        if let Some(end) = &mut self.end {
            end.code.get_or_insert(code);
            return;
        }
        if code == 0 || !self.router.initialize_answered() {
            self.finish(Some(code), now);
            return;
        }
        let out = self.router.current_died();
        self.send(out);
        let old = self
            .at(Role::Old)
            .filter(|at| self.children[*at].can_serve() && self.children[*at].until > now);
        match old {
            Some(at) => {
                tell("the new server ended; the old one goes on");
                let out = self.router.take_back();
                self.send(out);
                self.take_over(at, now);
                self.build_failed(build, now);
            }
            None => {
                if let Some(at) = self.at(Role::Next).or(self.at(Role::Proven)) {
                    if self.children[at].session != self.session {
                        // It was started for a session that has ended since.
                        self.stop_next(at, now);
                    }
                }
                self.died(code, now);
            }
        }
    }

    /// Tells the child at `at` of the death. The client's lines wait for its answer.
    fn take_over(&mut self, at: usize, now: Instant) {
        self.word.served_before = self.children[at].role == Role::Old;
        self.children[at].role = Role::Taking;
        self.children[at].until = now + self.cfg.times.start_limit;
        let out = self.router.tell(&self.word);
        self.send(out);
    }

    /// The child at `at` was told of the death, or had its time. It is the current one from here
    /// on, and gets the lines that the client sent since. When it did not take the word in, it
    /// would run the calls among them in a project that the agent does not think of.
    fn serve_again(&mut self, at: usize) {
        self.children[at].role = Role::Current;
        let mut refusal = None;
        if self.router.word_taken() != Some(true) {
            self.children[at].not_taken = self
                .word
                .moved
                .clone()
                .map(|moved| (moved, self.word.moved_workspace.clone()));
            refusal = self.word.refusal(None);
        }
        for line in std::mem::take(&mut self.held) {
            match &refusal {
                None => self.take_client_line(line),
                Some((error, way)) => {
                    let out = self.router.refuse_calls(line, &format!("{error} {way}"));
                    self.send(out);
                }
            }
        }
    }

    /// The new child ended before it took over, or took too long.
    fn next_failed(&mut self, build: Option<String>, code: i32, now: Instant) {
        self.router.forget_next();
        if self.end.is_some() {
            return;
        }
        if self.at(Role::Current).or(self.at(Role::Taking)).is_some() {
            tell("the new server did not start; the old one goes on");
            self.build_failed(build, now);
        } else if self.restart_at.is_none() {
            // Otherwise the current child ended in the same step and was counted.
            self.died(code, now);
        }
    }

    /// No server is left that serves the client: a new one is started, unless too many died.
    fn died(&mut self, code: i32, now: Instant) {
        let window = self.cfg.times.restart_window;
        self.deaths.retain(|death| now - *death < window);
        self.deaths.push(now);
        if self.deaths.len() > self.cfg.restarts as usize {
            self.finish(Some(code), now);
        } else if self.at(Role::Next).or(self.at(Role::Proven)).is_none() {
            // A child that is on its way for a swap takes over instead.
            self.restart_at = Some(now);
        }
    }

    fn build_failed(&mut self, build: Option<String>, now: Instant) {
        let Some(build) = build else { return };
        let before = self.failures.take().filter(|before| before.build == build);
        self.failures = Some(Failures {
            build,
            count: before.map_or(0, |before| before.count) + 1,
            again_at: now + self.cfg.times.retry,
        });
    }

    fn stop_next(&mut self, at: usize, now: Instant) {
        self.router.forget_next();
        self.children[at].leave(now, self.stop_wait);
        self.children[at].signal(libc::SIGTERM);
    }

    /// Ends every child by closing its stdin, and then the launcher. The answers that the current
    /// child still writes reach the client. After a stop signal the children keep their stdin.
    fn finish(&mut self, code: Option<i32>, now: Instant) {
        if self.end.is_some() {
            return;
        }
        self.begin_the_end(code, now);
        for child in &mut self.children {
            child.to.close();
        }
    }

    /// Ends every child by the signal that came, and then the launcher.
    fn stop(&mut self, signal: libc::c_int, now: Instant) {
        if self.end.is_none() {
            self.begin_the_end(None, now);
        }
        for child in &mut self.children {
            child.signal(signal);
            child.close_at.get_or_insert(now + self.signal_wait);
        }
    }

    fn begin_the_end(&mut self, code: Option<i32>, now: Instant) {
        let by = now + self.stop_wait;
        self.end = Some(End { code, by });
        self.restart_at = None;
        for child in &mut self.children {
            child.kill_by(by);
        }
    }

    // ---- Times ----

    fn keep_times(&mut self, now: Instant) {
        for child in &mut self.children {
            if child.close_at.is_some_and(|at| at <= now) {
                child.close_at = None;
                child.to.close();
            }
            if child.kill_at.is_some_and(|at| at <= now) {
                child.kill_at = None;
                let _ = child.process.kill();
            }
        }
        if self.end.is_some() {
            return;
        }
        if self.look_at <= now {
            self.look(now);
        }
        if let Some(at) = self.at(Role::Next) {
            if self.children[at].until <= now && !self.router.next_is_proven() {
                let build = self.children[at].build.clone();
                self.stop_next(at, now);
                self.next_failed(build, 1, now);
            }
        }
        if let Some(at) = self.at(Role::Old) {
            if self.children[at].until <= now {
                self.children[at].leave(now, self.stop_wait);
            }
        }
        if self.restart_at.is_some_and(|at| at <= now) {
            self.restart(now);
        }
    }

    /// Reads the marker. A new child of a build that it no longer names is given up.
    fn look(&mut self, now: Instant) {
        self.look_at = now + self.cfg.times.look;
        self.refused = false;
        self.marker = marker::read(&self.cfg.marker);
        if self.at(Role::Current).is_none() {
            return;
        }
        let named = self.marker.as_ref().map(|marker| &marker.sha256);
        if let Some(at) = self.at(Role::Next).or(self.at(Role::Proven)) {
            if self.children[at].build.as_ref() != named {
                self.stop_next(at, now);
            }
        }
    }

    /// Notes when the last tool call came or was answered. Other open requests can make the
    /// noted end of a call later, not earlier.
    fn note_calls(&mut self, now: Instant) {
        let seen = self.router.tool_calls_seen();
        self.call_open |= seen != self.calls_seen;
        self.calls_seen = seen;
        if self.call_open {
            self.last_call = now;
            self.call_open = self.router.in_flight() > 0;
        }
    }

    // ---- The swap ----

    fn restart(&mut self, now: Instant) {
        self.restart_at = None;
        let build = self.installed_build();
        match self.start(Role::Next, build, now) {
            Ok(()) => {
                let out = self.router.greet_next();
                self.send(out);
            }
            Err(error) => {
                tell(&format!("cannot start the server again: {error}"));
                self.died(1, now);
                self.restart_at = self.restart_at.map(|_| now + RESTART_PAUSE);
            }
        }
    }

    fn consider_a_swap(&mut self, now: Instant) {
        if self.end.is_some() {
            return;
        }
        if self.at(Role::Current).is_none() {
            if let Some(at) = self.at(Role::Taking) {
                if self.router.word_taken().is_some() || self.children[at].until <= now {
                    self.serve_again(at);
                }
                return;
            }
            let next = self.at(Role::Next).or(self.at(Role::Proven));
            if let Some(at) = next.filter(|_| self.router.next_is_proven()) {
                self.take_until = None;
                let out = self.router.change_over();
                self.send(out);
                self.take_over(at, now);
            }
            return;
        }
        if let Some(at) = self.at(Role::Next).filter(|_| self.router.next_is_proven()) {
            let build = self.children[at].build.clone();
            if self.installed_build() == build {
                self.children[at].role = Role::Proven;
            } else {
                self.stop_next(at, now);
                self.next_failed(build, 1, now);
            }
        }
        match self.router.take_ready() {
            Some(Ready::No { .. }) => self.refused = true,
            // A yes from before a line of the client says nothing about now.
            Some(Ready::Yes { session }) if !self.client_spoke && self.router.in_flight() == 0 => {
                self.said_yes(session, now);
            }
            _ => {}
        }
        if self.wants_a_swap(now) && self.is_a_moment(now) {
            let out = self.router.ask_ready();
            if !out.is_empty() {
                self.client_spoke = false;
                self.send(out);
            }
        }
    }

    /// Whether there is something to ask the current child for.
    fn wants_a_swap(&self, now: Instant) -> bool {
        self.at(Role::Current).is_some()
            && !self.refused
            && super::swaps_under(self.router.client_name())
            && self.router.initialized()
            && self.at(Role::Next).is_none()
            && (self.at(Role::Proven).is_some() || self.release_waits(now))
    }

    fn is_a_moment(&self, now: Instant) -> bool {
        let take = self.take_until.is_some_and(|until| now < until);
        self.router.in_flight() == 0 && (take || now >= self.last_call + self.cfg.times.quiet)
    }

    /// Whether the marker names a build that the current child is not and that may be tried.
    fn release_waits(&self, now: Instant) -> bool {
        let (Some(marker), Some(at)) = (&self.marker, self.at(Role::Current)) else {
            return false;
        };
        let failures = self.failures.as_ref();
        self.children[at].build.as_ref() != Some(&marker.sha256)
            && self.not_installed.as_ref() != Some(marker)
            && failures
                .filter(|failures| failures.build == marker.sha256)
                .is_none_or(|failures| failures.count < TRIES && now >= failures.again_at)
    }

    /// The current child can be replaced now: by the new child that waits, or it is time to
    /// start one.
    fn said_yes(&mut self, session: Option<String>, now: Instant) {
        if self.passes_claude_session() && session.is_some() {
            self.session = session;
        }
        if let Some(at) = self.at(Role::Proven) {
            if self.children[at].session == self.session {
                self.change_over(at, now);
                return;
            }
            // It was started for a session that has ended since.
            self.stop_next(at, now);
        }
        self.marker = marker::read(&self.cfg.marker);
        if !self.release_waits(now) {
            return;
        }
        let build = self.installed_build();
        if build.as_ref() != self.marker.as_ref().map(|marker| &marker.sha256) {
            self.not_installed = self.marker.clone();
            return;
        }
        match self.start(Role::Next, build.clone(), now) {
            Ok(()) => {
                let out = self.router.greet_next();
                self.send(out);
            }
            Err(error) => {
                tell(&format!("cannot start the new server: {error}"));
                self.build_failed(build, now);
            }
        }
    }

    /// The child at `next` is the current one from here on, and the one before it the old one.
    fn change_over(&mut self, next: usize, now: Instant) {
        if let Some(old) = self.at(Role::Old) {
            self.children[old].leave(now, self.stop_wait);
        }
        if let Some(current) = self.at(Role::Current) {
            self.children[current].role = Role::Old;
            self.children[current].until = now + self.cfg.times.keep_old;
        }
        self.children[next].role = Role::Current;
        self.take_until = None;
        let out = self.router.change_over();
        self.send(out);
    }
}

/// Says one line on stderr, if stderr takes it at once. A reader that is gone or does not read
/// costs the line and nothing else: `eprintln!` would panic on the first, and wait on the
/// second. Only a child that fills the last of a shared stderr between the look and the write
/// can still make the write wait.
fn tell(text: &str) {
    let mut polled = libc::pollfd {
        fd: libc::STDERR_FILENO,
        events: libc::POLLOUT,
        revents: 0,
    };
    // SAFETY: `polled` is one valid `pollfd` for the length of the call.
    let count = unsafe { libc::poll(&mut polled, 1, 0) };
    if count > 0 && polled.revents & libc::POLLOUT != 0 {
        let line = format!("codescout launcher: {text}\n");
        let _ = std::io::stderr().write_all(line.as_bytes());
    }
}

/// Whether the process ended, without collecting it.
fn has_ended(process: &std::process::Child) -> bool {
    let options = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
    // SAFETY: an all-zero `siginfo_t` is a valid value, and the call writes only to it.
    unsafe {
        let mut info: libc::siginfo_t = std::mem::zeroed();
        // With `WNOHANG` it stays zero while the process runs. An error: the system keeps no
        // status, so it ended.
        libc::waitid(libc::P_PID, process.id(), &mut info, options) != 0 || info.si_signo != 0
    }
}

/// The exit code of the launcher for a child that ended like this: 1 after a signal.
fn code_of(status: ExitStatus) -> i32 {
    status.code().unwrap_or(1)
}

/// The bytes that one side has not taken yet.
struct Writer {
    file: Option<File>,
    queue: VecDeque<u8>,
    /// Close the file once the queue is empty.
    closing: bool,
}

impl Writer {
    fn new(file: File) -> std::io::Result<Self> {
        non_blocking(file.as_raw_fd())?;
        Ok(Self {
            file: Some(file),
            queue: VecDeque::new(),
            closing: false,
        })
    }

    fn queue(&mut self, line: &[u8]) {
        if self.is_open() {
            self.queue.extend(line);
            self.queue.push_back(b'\n');
        }
    }

    /// Writes until the queue is empty or the other side takes no more for now.
    fn write(&mut self) -> std::io::Result<()> {
        while let (Some(file), false) = (&mut self.file, self.queue.is_empty()) {
            match file.write(self.queue.as_slices().0) {
                Ok(count) => drop(self.queue.drain(..count)),
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(()),
                Err(error) => return Err(error),
            }
        }
        if self.closing {
            self.file = None;
        }
        Ok(())
    }

    /// Takes no more lines, and closes once the queued ones are written.
    fn close(&mut self) {
        self.closing = true;
        if self.queue.is_empty() {
            self.file = None;
        }
    }

    fn drop_now(&mut self) {
        self.file = None;
        self.queue.clear();
    }

    fn is_open(&self) -> bool {
        self.file.is_some() && !self.closing
    }

    fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// The file, while something waits to be written to it.
    fn waiting(&self) -> Option<&File> {
        self.file.as_ref().filter(|_| !self.queue.is_empty())
    }
}

/// Cuts a stream of bytes into lines.
#[derive(Default)]
struct Lines {
    open: Vec<u8>,
}

impl Lines {
    /// The lines that `bytes` ends, without their `\n`.
    fn feed(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut parts = bytes.split(|byte| *byte == b'\n');
        let mut lines = Vec::new();
        let mut part = parts.next().unwrap_or_default();
        for next in parts {
            self.open.extend_from_slice(part);
            lines.push(std::mem::take(&mut self.open));
            part = next;
        }
        self.open.extend_from_slice(part);
        lines
    }

    /// The bytes after the last line.
    fn rest(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.open)
    }
}

/// What one read gave.
#[derive(Clone, Copy)]
enum Got {
    Bytes(usize),
    /// Nothing for now.
    Nothing,
    /// The other side closed, or the descriptor cannot be read.
    End,
}

fn read_some(mut file: &File, buffer: &mut [u8]) -> Got {
    loop {
        return match file.read(buffer) {
            Ok(0) => Got::End,
            Ok(count) => Got::Bytes(count),
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) if error.kind() == ErrorKind::WouldBlock => Got::Nothing,
            Err(_) => Got::End,
        };
    }
}

fn close_on_exec(fd: RawFd) -> std::io::Result<()> {
    add_flag(fd, libc::F_GETFD, libc::F_SETFD, libc::FD_CLOEXEC)
}

pub(super) fn non_blocking(fd: RawFd) -> std::io::Result<()> {
    add_flag(fd, libc::F_GETFL, libc::F_SETFL, libc::O_NONBLOCK)
}

fn add_flag(fd: RawFd, get: i32, set: i32, flag: i32) -> std::io::Result<()> {
    // SAFETY: `get` and `set` are the two `fcntl` commands of one integer flag word; no pointer
    // is passed.
    let done = unsafe {
        let flags = libc::fcntl(fd, get);
        flags != -1 && libc::fcntl(fd, set, flags | flag) != -1
    };
    if done {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{PipeReader, PipeWriter};
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn lines_are_cut_where_they_end_and_not_where_a_read_ends() {
        let mut lines = Lines::default();
        assert_eq!(lines.feed(b"ab"), Vec::<Vec<u8>>::new());
        assert_eq!(lines.feed(b"c\n\nde\nf"), [&b"abc"[..], b"", b"de"]);
        assert_eq!(lines.feed(b"\n"), [b"f"]);
        assert_eq!(lines.feed(b"g"), Vec::<Vec<u8>>::new());
        assert_eq!(lines.rest(), b"g");
        assert_eq!(lines.rest(), b"");
    }

    #[test]
    fn a_closing_writer_writes_its_queue_first_and_takes_no_more() {
        let (mut from, to) = std::io::pipe().unwrap();
        let mut writer = Writer::new(File::from(OwnedFd::from(to))).unwrap();
        let line = vec![b'x'; 1 << 20];
        writer.queue(&line);
        writer.close();
        writer.queue(b"late");
        // The reader starts late: a write that blocks would wait for it and end with an empty
        // queue.
        let reader = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            let mut read = Vec::new();
            from.read_to_end(&mut read).unwrap();
            read
        });
        writer.write().unwrap();
        assert!(!writer.is_empty(), "a pipe holds less than the line");
        while writer.waiting().is_some() {
            writer.write().unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
        // The reader ends, so the file is closed, with nothing after the line.
        let read = reader.join().unwrap();
        assert_eq!(read.len(), line.len() + 1);
        assert_eq!(read[..line.len()], line);
    }

    /// A program of the shell. `cp` writes it: no fork of this process can hold it open for
    /// writing, which would make its start fail.
    fn program(dir: &std::path::Path, text: &str) -> PathBuf {
        let source = dir.join("source");
        let program = dir.join("server");
        std::fs::write(&source, format!("#!/bin/sh\n{text}\n")).unwrap();
        std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut copy = Command::new("cp");
        let copied = copy.arg("-p").args([&source, &program]).status().unwrap();
        assert!(copied.success());
        program
    }

    /// A launcher of `program`, with the client's two ends and that of the signals.
    fn pump(program: PathBuf) -> (Pump, PipeWriter, PipeReader, PipeWriter) {
        let config = Config {
            marker: program.with_file_name("no-marker"),
            slots: program.with_file_name("slots"),
            program,
            command: Vec::new(),
            args: Vec::new(),
            client_pid: 1,
            times: Times::default(),
            restarts: 3,
        };
        let (client_in, to) = std::io::pipe().unwrap();
        let (from, client_out) = std::io::pipe().unwrap();
        let (wake, signal) = std::io::pipe().unwrap();
        let pump = Pump::new(config, client_in.into(), client_out.into(), wake.into()).unwrap();
        (pump, to, from, signal)
    }

    /// Waits until the child has ended, and leaves it to be collected.
    fn wait_for_the_end(child: &Child) {
        // SAFETY: an all-zero `siginfo_t` is a valid value, and the call writes only to it.
        let waited = unsafe {
            let mut info: libc::siginfo_t = std::mem::zeroed();
            let options = libc::WEXITED | libc::WNOWAIT;
            libc::waitid(libc::P_PID, child.process.id(), &mut info, options)
        };
        assert_eq!(waited, 0);
    }

    /// What a child wrote before it ended is read when its end is seen, also when a process
    /// that it started holds its stdout open.
    #[test]
    fn the_last_lines_of_a_dead_child_reach_the_client() {
        for orphan in ["", "sleep 3 &"] {
            let dir = tempfile::tempdir().unwrap();
            let program = program(dir.path(), &format!("{orphan}\necho one\necho two\nexit 5"));
            let (mut pump, _to, _from, _signal) = pump(program);
            wait_for_the_end(&pump.children[0]);
            pump.collect_ended(Instant::now());
            assert_eq!(pump.client_out.queue, b"one\ntwo\n");
            assert_eq!(pump.end.unwrap().code, Some(5));
        }
    }

    #[test]
    fn a_server_that_ends_together_with_the_next_one_is_one_death() {
        let dir = tempfile::tempdir().unwrap();
        let (mut pump, _to, _from, _signal) = pump(program(dir.path(), "exit 5"));
        let initialize = br#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#;
        pump.router.from_client(initialize.to_vec());
        let answer = br#"{"jsonrpc":"2.0","id":0,"result":{}}"#;
        pump.router.from_current(answer.to_vec());
        pump.start(Role::Next, None, Instant::now()).unwrap();
        for child in &pump.children {
            wait_for_the_end(child);
        }
        pump.collect_ended(Instant::now());
        assert!(pump.children.is_empty());
        assert_eq!(pump.deaths.len(), 1);
        assert!(pump.restart_at.is_some());
    }

    /// Ends when its stdin does.
    const READS: &str = "while read -r line; do :; done";

    /// A server on its way for a swap takes over.
    #[test]
    fn a_death_with_a_new_server_on_its_way_starts_no_second_one() {
        for role in [None, Some(Role::Next), Some(Role::Proven)] {
            let dir = tempfile::tempdir().unwrap();
            let (mut pump, _to, _from, _signal) = pump(program(dir.path(), READS));
            let now = Instant::now();
            if let Some(role) = role {
                pump.start(role, None, now).unwrap();
            }
            pump.died(1, now);
            assert_eq!(pump.deaths.len(), 1);
            assert_eq!(pump.restart_at.is_some(), role.is_none(), "{role:?}");
        }
    }

    /// Makes the router take the next child for one that listed its tools.
    fn prove_next(router: &mut Router) {
        let mut asked = router.greet_next();
        while let Some(Out { line, .. }) = asked.pop() {
            let request: serde_json::Value = serde_json::from_slice(&line).unwrap();
            let tools = serde_json::json!([{"name": "grep"}]);
            let answer = serde_json::json!({"id": request["id"], "result": {"tools": tools}});
            asked = router.from_next(answer.to_string().into_bytes());
        }
        assert!(router.next_is_proven());
    }

    /// Otherwise the client's lines would wait for ever.
    #[test]
    fn with_no_current_child_a_new_one_takes_over_whether_it_waited_or_not() {
        for role in [Role::Next, Role::Proven] {
            let dir = tempfile::tempdir().unwrap();
            let (mut pump, _to, _from, _signal) = pump(program(dir.path(), READS));
            let initialize = br#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#;
            pump.router.from_client(initialize.to_vec());
            let now = Instant::now();
            pump.children[0].role = Role::Leaving;
            pump.start(role, None, now).unwrap();
            prove_next(&mut pump.router);
            pump.take_client_line(b"held".to_vec());
            pump.consider_a_swap(now);
            assert_eq!(pump.children[1].role, Role::Taking);
            let word = pump.children[1].to.queue.make_contiguous();
            let word: serde_json::Value = serde_json::from_slice(word).unwrap();
            assert_eq!(word["method"], "codescout/tookOver");
            pump.children[1].to.queue.clear();
            // Nothing else comes until the answer.
            pump.consider_a_swap(now);
            assert_eq!(pump.children[1].to.queue, b"");
            let answer = serde_json::json!({"id": word["id"], "result": {}});
            pump.take_child_lines(Role::Taking, vec![answer.to_string().into_bytes()]);
            pump.consider_a_swap(now);
            assert_eq!(pump.children[1].role, Role::Current);
            assert_eq!(pump.children[1].to.queue, b"held\n");
        }
    }

    /// A server killed in `Taking` before it answers `codescout/tookOver` does not overwrite
    /// `word` and does not lose or duplicate held calls: the third server receives the same
    /// `moved` (and `moved_workspace`) and gets each held line once.
    #[test]
    fn a_server_killed_while_taking_over_hands_the_same_word_and_held_calls_to_the_third() {
        let dir = tempfile::tempdir().unwrap();
        let (mut pump, _to, _from, _signal) = pump(program(dir.path(), READS));
        let initialize = br#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#;
        pump.router.from_client(initialize.to_vec());
        let answer = br#"{"jsonrpc":"2.0","id":0,"result":{}}"#;
        pump.router.from_current(answer.to_vec());
        let now = Instant::now();

        // First server recorded a moved workspace member in its slot, then died.
        std::fs::create_dir_all(&pump.cfg.slots).unwrap();
        let first_pid = pump.children[0].process.id();
        std::fs::write(
            pump.cfg.slots.join(format!("{first_pid}.json")),
            r#"{"pid":1,"session":"s","moved":{"to":"/b/api"},"moved_workspace":"/b"}"#,
        )
        .unwrap();
        pump.children[0].process.kill().unwrap();
        wait_for_the_end(&pump.children[0]);
        pump.collect_ended(now);
        assert!(pump.children.is_empty());
        assert_eq!(pump.word.moved, Some(Moved::To("/b/api".into())));
        assert_eq!(pump.word.moved_workspace.as_deref(), Some("/b"));

        // Client sends two calls while no server is current.
        pump.take_client_line(b"call-one".to_vec());
        pump.take_client_line(b"call-two".to_vec());

        // Second server starts, proves itself, enters `Taking`, and is killed before answering.
        pump.restart(now);
        prove_next(&mut pump.router);
        pump.consider_a_swap(now);
        assert_eq!(pump.children[0].role, Role::Taking);
        pump.children[0].process.kill().unwrap();
        wait_for_the_end(&pump.children[0]);
        pump.collect_ended(now);
        assert!(pump.children.is_empty());
        assert!(pump.restart_at.is_some());
        assert_eq!(pump.held.len(), 2);

        // Third server starts, proves itself, receives the SAME word, answers it, and gets each
        // held line once.
        pump.restart(now);
        prove_next(&mut pump.router);
        pump.children[0].to.queue.clear();
        pump.consider_a_swap(now);
        assert_eq!(pump.children[0].role, Role::Taking);
        let word: serde_json::Value =
            serde_json::from_slice(pump.children[0].to.queue.make_contiguous()).unwrap();
        assert_eq!(word["method"], "codescout/tookOver");
        assert_eq!(word["params"]["moved"], serde_json::json!({"to": "/b/api"}));
        assert_eq!(word["params"]["moved_workspace"], "/b");
        pump.children[0].to.queue.clear();

        let ok = serde_json::json!({"id": word["id"], "result": {}});
        pump.take_child_lines(Role::Taking, vec![ok.to_string().into_bytes()]);
        pump.consider_a_swap(now);
        assert_eq!(pump.children[0].role, Role::Current);
        assert_eq!(pump.children[0].to.queue, b"call-one\ncall-two\n");
        assert!(pump.held.is_empty());

        for child in &mut pump.children {
            child.process.kill().unwrap();
            child.process.wait().unwrap();
        }
    }

    /// `collect_ended` reads the slot of a dead `Current` child BEFORE `try_wait` collects its
    /// process: until then `process_alive(pid)` is still true so no other server's `gc` removes
    /// the slot. Uses a FIFO at `{pid}.json` so the writer thread unblocks at the exact instant
    /// `read_slot` opens the file and observes `process_alive(pid)` deterministically.
    #[test]
    fn the_slot_of_a_dead_server_is_read_before_its_process_is_collected() {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::OpenOptionsExt;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;

        let dir = tempfile::tempdir().unwrap();
        let (mut pump, _to, _from, _signal) = pump(program(dir.path(), "exit 5"));
        wait_for_the_end(&pump.children[0]);
        let pid = pump.children[0].process.id();
        assert!(
            crate::platform::process_alive(pid),
            "precondition: an uncollected zombie is still alive to kill(pid, 0)"
        );

        std::fs::create_dir_all(&pump.cfg.slots).unwrap();
        let fifo = pump.cfg.slots.join(format!("{pid}.json"));
        let c_fifo = CString::new(fifo.as_os_str().as_bytes()).unwrap();
        // SAFETY: `c_fifo` is a NUL-terminated path with mode 0600.
        assert_eq!(unsafe { libc::mkfifo(c_fifo.as_ptr(), 0o600) }, 0);

        let after_collect = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&after_collect);
        let fifo_writer = fifo.clone();
        let writer = std::thread::spawn(move || {
            // Blocks until `read_slot` opens the FIFO for reading (or the fallback non-blocking
            // reader opens it after `collect_ended` if a mutant skipped `read_slot`).
            let mut file = File::create(&fifo_writer).unwrap();
            let during_collect = !flag.load(Ordering::SeqCst);
            let alive_during_read = crate::platform::process_alive(pid);
            let payload =
                br#"{"pid":1,"session":"s","moved":{"to":"/b/api"},"moved_workspace":"/b"}"#;
            let _ = file.write_all(payload);
            (during_collect, alive_during_read)
        });
        // Watchdog: if the writer thread panics or a future change opens the FIFO a second time,
        // wait up to 15s and then retry opening the write end non-blocking until `done` or an
        // open succeeds (retrying handles `ENXIO` if no reader is blocked yet), so `collect_ended`
        // can never hang.
        let watchdog_done = Arc::clone(&done);
        let fifo_watchdog = fifo.clone();
        let watchdog = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(15);
            while !watchdog_done.load(Ordering::SeqCst) {
                if Instant::now() >= deadline {
                    while !watchdog_done.load(Ordering::SeqCst) {
                        if std::fs::OpenOptions::new()
                            .write(true)
                            .custom_flags(libc::O_NONBLOCK)
                            .open(&fifo_watchdog)
                            .is_ok()
                        {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        });

        pump.collect_ended(Instant::now());
        after_collect.store(true, Ordering::SeqCst);
        // Unblock the writer thread if a mutant removed `read_slot` altogether.
        let _unblock = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&fifo);
        done.store(true, Ordering::SeqCst);
        let _ = watchdog.join();

        let (during_collect, alive_during_read) = writer.join().unwrap();
        assert!(during_collect, "read_slot must run during collect_ended");
        assert!(
            alive_during_read,
            "the child process was collected before read_slot opened its slot"
        );
        assert!(
            !crate::platform::process_alive(pid),
            "collect_ended must collect the child after reading its slot"
        );
        assert_eq!(pump.word.moved, Some(Moved::To("/b/api".into())));
        assert_eq!(pump.word.moved_workspace.as_deref(), Some("/b"));
    }

    /// A server that failed beside one that takes over is no death of the session's server.
    #[test]
    fn a_new_server_that_fails_while_the_old_one_takes_over_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let (mut pump, _to, _from, _signal) = pump(program(dir.path(), READS));
        let now = Instant::now();
        pump.children[0].role = Role::Old;
        pump.take_over(0, now);
        pump.next_failed(Some("b".to_string()), 1, now);
        assert!(pump.restart_at.is_none() && pump.deaths.is_empty());
        assert_eq!(pump.failures.unwrap().count, 1);
    }

    /// An old child whose stdin or stdout is closed is not taken back.
    #[test]
    fn an_old_child_that_can_no_longer_serve_does_not_take_over() {
        for broken in ["", "stdin", "stdout"] {
            let dir = tempfile::tempdir().unwrap();
            let (mut pump, _to, _from, _signal) = pump(program(dir.path(), READS));
            let initialize = br#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#;
            pump.router.from_client(initialize.to_vec());
            let answer = br#"{"jsonrpc":"2.0","id":0,"result":{}}"#;
            pump.router.from_current(answer.to_vec());
            let now = Instant::now();
            let old = &mut pump.children[0];
            old.role = Role::Old;
            old.until = now + Duration::from_secs(60);
            match broken {
                "stdin" => old.to.drop_now(),
                "stdout" => old.from = None,
                _ => {}
            }
            pump.current_ended(None, 1, now);
            let taken = pump.children[0].role == Role::Taking;
            assert_eq!(taken, broken.is_empty(), "{broken}");
            assert_eq!(pump.restart_at.is_some(), !taken, "{broken}");
        }
    }

    /// It can read nothing any more, so it gets the time of a normal end.
    #[test]
    fn a_child_that_closes_its_stdin_is_given_up_at_the_next_write() {
        let dir = tempfile::tempdir().unwrap();
        let text = "exec <&-\nwhile :; do sleep 0.1; done";
        let (mut pump, _to, _from, _signal) = pump(program(dir.path(), text));
        let now = Instant::now();
        while pump.children[0].to.is_open() && now.elapsed() < Duration::from_secs(5) {
            pump.children[0].to.queue(b"line");
            pump.write_all(now);
            std::thread::sleep(Duration::from_millis(5));
        }
        let child = &mut pump.children[0];
        child.process.kill().unwrap();
        child.process.wait().unwrap();
        assert!(!child.to.is_open());
        assert_eq!(child.kill_at, Some(now + pump.stop_wait));
    }

    #[test]
    fn an_old_child_that_does_not_end_is_killed_while_the_launcher_runs() {
        let dir = tempfile::tempdir().unwrap();
        let text = "while :; do sleep 0.1; done";
        let (mut pump, _to, _from, _signal) = pump(program(dir.path(), text));
        pump.stop_wait = Duration::from_millis(100);
        let now = Instant::now();
        pump.children[0].role = Role::Old;
        pump.children[0].until = now;
        pump.start(Role::Current, None, now).unwrap();
        while pump.children.len() > 1 && now.elapsed() < Duration::from_secs(5) {
            pump.keep_times(Instant::now());
            pump.collect_ended(Instant::now());
            std::thread::sleep(Duration::from_millis(5));
        }
        let left: Vec<Role> = pump.children.iter().map(|child| child.role).collect();
        for child in &mut pump.children {
            child.process.kill().unwrap();
            child.process.wait().unwrap();
        }
        assert_eq!(left, [Role::Current]);
        assert!(pump.end.is_none());
    }

    /// Such a child can answer nothing, so the client would wait for ever.
    #[test]
    fn a_child_that_closes_its_stdout_and_lives_is_killed() {
        let dir = tempfile::tempdir().unwrap();
        let text = "exec >&-\nwhile :; do sleep 0.1; done";
        let (mut pump, _to, _from, _signal) = pump(program(dir.path(), text));
        pump.stop_wait = Duration::from_millis(300);
        assert_eq!(pump.serve(), 1);
    }

    /// A program that ignores `SIGTERM` and then does `text`, and waits until it does.
    fn pump_without_sigterm(
        dir: &std::path::Path,
        text: &str,
    ) -> (Pump, PipeWriter, PipeReader, PipeWriter) {
        let started = dir.join("started");
        let text = format!("trap '' TERM\n: > '{}'\n{text}", started.display());
        let pump = pump(program(dir, &text));
        let end = Instant::now() + Duration::from_secs(20);
        while !started.exists() {
            assert!(Instant::now() < end, "the child did not start");
            std::thread::sleep(Duration::from_millis(5));
        }
        pump
    }

    /// Its stdin is still open when the signal comes, or it could not record the signal as the
    /// reason of its exit. A child that does not end on the signal then loses its stdin.
    #[test]
    fn a_child_loses_its_stdin_only_some_time_after_a_stop_signal() {
        let dir = tempfile::tempdir().unwrap();
        let text = "while read -r line; do :; done\nexit 7";
        let (mut pump, _to, _from, mut signal) = pump_without_sigterm(dir.path(), text);
        pump.signal_wait = Duration::from_millis(300);
        let asked = Instant::now();
        signal.write_all(&[libc::SIGTERM as u8]).unwrap();
        assert_eq!(pump.serve(), 7, "it was killed");
        assert!(asked.elapsed() >= Duration::from_millis(300));
    }

    /// A child that ignores the end of its stdin and `SIGTERM` is killed after the wait.
    #[test]
    fn a_child_that_does_not_stop_is_killed() {
        for stop_by_signal in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let text = "while :; do sleep 0.1; done";
            let (mut pump, to, _from, mut signal) = pump_without_sigterm(dir.path(), text);
            pump.stop_wait = Duration::from_millis(300);
            let pid = pump.children[0].process.id() as libc::pid_t;
            let asked = Instant::now();
            if stop_by_signal {
                signal.write_all(&[libc::SIGTERM as u8]).unwrap();
            } else {
                drop(to);
            }
            assert_eq!(pump.serve(), 1);
            assert!(asked.elapsed() >= Duration::from_millis(300));
            // SAFETY: signal 0 only asks whether the process is there.
            assert_ne!(unsafe { libc::kill(pid, 0) }, 0);
        }
    }
}
