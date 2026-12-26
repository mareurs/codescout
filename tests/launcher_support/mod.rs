//! What the launcher tests share: the temp folder, the client's side of the pipes and the
//! real server with temp state.

// Each test file uses its own part.
#![allow(dead_code)]

use std::io::{PipeReader, PipeWriter, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use codescout::launcher::marker;
use serde_json::{json, Value};

pub const BINARY: &str = env!("CARGO_BIN_EXE_codescout");
/// How long a test waits for a line, a swap or the end before it fails.
pub const PATIENCE: Duration = Duration::from_secs(20);
pub const LIST_CHANGED: &str = "notifications/tools/list_changed";

pub fn marker_path(dir: &Path) -> PathBuf {
    dir.join("state/codescout/release.json")
}

/// Replaces `target` with `source` in one step, keeping its mode. `cp` writes the file, so that
/// this process never holds it open for writing: a child of another test, forked at that moment,
/// would hold it too and the start would fail.
pub fn put(source: &Path, target: &Path) {
    let staged = target.with_file_name("staged");
    let copied = Command::new("cp")
        .arg("-p")
        .args([source, &staged])
        .status()
        .unwrap();
    assert!(copied.success());
    std::fs::rename(&staged, target).unwrap();
}

/// The folder of one test: the program, the marker and the log of the children.
pub struct Place {
    pub dir: tempfile::TempDir,
}

impl Place {
    pub fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    pub fn program(&self) -> PathBuf {
        self.dir.path().join("server")
    }

    pub fn marker(&self) -> PathBuf {
        self.dir.path().join("release.json")
    }

    pub fn install_script(&self, script: &str) {
        self.install_script_as(script, &self.program());
    }

    /// Replaces `target` with `script`, as [`put`] does.
    pub fn install_script_as(&self, script: &str, target: &Path) {
        let source = self.dir.path().join("source");
        std::fs::write(&source, script).unwrap();
        std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o755)).unwrap();
        put(&source, target);
    }
}

/// Whether the process with this pid runs or was not waited for yet.
pub fn is_there(pid: &Value) -> bool {
    let pid = pid.as_i64().unwrap() as i32;
    // SAFETY: signal 0 only asks whether the process is there.
    unsafe { libc::kill(pid, 0) == 0 }
}

pub fn wait_until(what: &str, mut holds: impl FnMut() -> bool) {
    let end = Instant::now() + PATIENCE;
    while !holds() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The client's side of the pipes: to a process, or to a launcher in a thread of this one.
pub struct Client {
    pub to: Option<PipeWriter>,
    pub from: PipeReader,
    pub read: Vec<u8>,
    pub wake: PipeWriter,
    pub ended: Receiver<i32>,
    /// The id of the last request.
    pub id: u64,
    /// Methods of the notifications that `answer` read on its way.
    pub heard: Vec<String>,
}

impl Client {
    /// Starts `command` as a client does, and gives its pid. Its exit code is -1 after a signal.
    pub fn spawn(mut command: Command) -> (Self, u32) {
        let (process_in, to) = std::io::pipe().unwrap();
        let (from, process_out) = std::io::pipe().unwrap();
        let mut process = command
            .stdin(process_in)
            .stdout(process_out)
            .spawn()
            .unwrap();
        // It holds the process's ends of the pipes.
        drop(command);
        let pid = process.id();
        let (end, ended) = channel();
        std::thread::spawn(move || {
            let code = process.wait().unwrap().code();
            let _ = end.send(code.unwrap_or(-1));
        });
        let (_, no_wake) = std::io::pipe().unwrap();
        (Self::on(to, from, no_wake, ended), pid)
    }

    pub fn on(to: PipeWriter, from: PipeReader, wake: PipeWriter, ended: Receiver<i32>) -> Self {
        Self {
            to: Some(to),
            from,
            read: Vec::new(),
            wake,
            ended,
            id: 0,
            heard: Vec::new(),
        }
    }

    /// The client's side of the greeting.
    pub fn greet(&mut self, name: &str) {
        self.initialize(name);
        assert!(self.answer(0)["result"].is_object());
        self.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    }

    pub fn initialize(&mut self, name: &str) {
        let params = json!({"protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": name, "version": "1"}});
        self.send(&json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": params}));
    }

    pub fn send_bytes(&mut self, bytes: &[u8]) {
        self.to.as_mut().unwrap().write_all(bytes).unwrap();
    }

    pub fn send(&mut self, message: &Value) {
        self.send_bytes(format!("{message}\n").as_bytes());
    }

    /// Sends a tool call and gives its id.
    pub fn ask(&mut self, tool: &str, args: Value) -> u64 {
        self.id += 1;
        let request = tool_call(self.id, tool, args);
        self.send(&request);
        self.id
    }

    /// The next message, or `None` when none comes in time or the launcher closed.
    pub fn next_within(&mut self, time: Duration) -> Option<Value> {
        let end = Instant::now() + time;
        let mut looked = 0;
        loop {
            if let Some(at) = self.read[looked..].iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = self.read.drain(..=looked + at).collect();
                return Some(serde_json::from_slice(&line).unwrap());
            }
            looked = self.read.len();
            let left = end.saturating_duration_since(Instant::now());
            let mut polled = libc::pollfd {
                fd: self.from.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: `polled` is one valid `pollfd` for the length of the call.
            if unsafe { libc::poll(&mut polled, 1, left.as_millis() as i32) } <= 0 {
                return None;
            }
            let mut chunk = [0; 1 << 16];
            match self.from.read(&mut chunk).unwrap() {
                0 => return None,
                count => self.read.extend_from_slice(&chunk[..count]),
            }
        }
    }

    pub fn next(&mut self) -> Value {
        self.next_within(PATIENCE).expect("no line in time")
    }

    /// The answer to one request. Another answer before it fails the test.
    pub fn answer(&mut self, id: u64) -> Value {
        loop {
            let message = self.next();
            match message["method"].as_str() {
                Some(method) => self.heard.push(method.to_string()),
                None => {
                    assert_eq!(message["id"], id, "{message}");
                    return message;
                }
            }
        }
    }

    pub fn call(&mut self, tool: &str, args: Value) -> String {
        let id = self.ask(tool, args);
        let answer = self.answer(id);
        let text = answer["result"]["content"][0]["text"].as_str();
        text.unwrap_or_else(|| panic!("{answer}")).to_string()
    }

    /// Waits for the swap: the next line is the one `list_changed`.
    pub fn expect_list_changed(&mut self) {
        assert_eq!(self.next(), list_changed());
    }
}

pub fn tool_call(id: u64, tool: &str, args: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": {"name": tool, "arguments": args}})
}

pub fn list_changed() -> Value {
    json!({"jsonrpc": "2.0", "method": LIST_CHANGED})
}

/// The project and the state of real servers, all in one temp folder.
pub struct Real {
    pub place: Place,
}

impl Real {
    pub fn new() -> Self {
        let real = Self {
            place: Place::new(),
        };
        for name in ["project", "home", "run", "tmp", "bin"] {
            std::fs::create_dir(real.path(name)).unwrap();
        }
        let private = std::fs::Permissions::from_mode(0o700);
        std::fs::set_permissions(real.path("run"), private).unwrap();
        std::fs::write(real.path("workspace.toml"), "").unwrap();
        real
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.place.dir.path().join(name)
    }

    pub fn marker(&self) -> PathBuf {
        marker_path(self.place.dir.path())
    }

    /// The whole environment of a real server: each folder that codescout derives from it is in
    /// the temp folder, and nothing of the session that runs the tests is left.
    pub fn env(&self) -> Vec<(&'static str, PathBuf)> {
        vec![
            ("PATH", std::env::var_os("PATH").unwrap().into()),
            ("HOME", self.path("home")),
            ("XDG_STATE_HOME", self.path("state")),
            ("XDG_CACHE_HOME", self.path("cache")),
            ("XDG_CONFIG_HOME", self.path("config")),
            ("XDG_DATA_HOME", self.path("data")),
            ("XDG_RUNTIME_DIR", self.path("run")),
            ("TMPDIR", self.path("tmp")),
            ("LIBRARIAN_WORKSPACE", self.path("workspace.toml")),
            ("LIBRARIAN_DB", self.path("catalog.db")),
        ]
    }

    /// `codescout start` as a client runs it.
    pub fn start(&self) -> Command {
        self.start_of(Path::new(BINARY))
    }

    /// [`Real::start`], with `program` as the codescout that the client runs.
    pub fn start_of(&self, program: &Path) -> Command {
        let mut command = Command::new(program);
        command
            .args(["start", "--project"])
            .arg(self.path("project"))
            .current_dir(self.path("project"))
            .env_clear()
            .envs(self.env());
        command
    }

    /// Installs a build that runs the real server through `run`, and names it in `marker`; `tag`
    /// makes its hash its own.
    pub fn release(&self, run: &str, marker: &Path, tag: &str) {
        let script = format!("#!/bin/sh\n{run} '{BINARY}' \"$@\"\n# {tag}\n");
        self.place.install_script(&script);
        marker::write(marker, &self.place.program(), tag).unwrap();
    }

    /// The slots of the servers, by pid.
    pub fn slots(&self) -> Vec<Value> {
        let Ok(dir) = std::fs::read_dir(self.path("state/codescout/servers")) else {
            return Vec::new();
        };
        let mut slots: Vec<Value> = dir
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|end| end == "json"))
            .map(|path| serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap())
            .collect();
        slots.sort_by_key(|slot| slot["pid"].as_u64());
        slots
    }

    /// The slot of the only server.
    pub fn slot(&self) -> Value {
        let mut slots = self.slots();
        assert_eq!(slots.len(), 1, "{slots:?}");
        slots.remove(0)
    }
}

pub fn signal(pid: u32, signal: i32) {
    // SAFETY: `kill` takes plain integers; the test started this process and it was not waited
    // for yet.
    assert_eq!(unsafe { libc::kill(pid as i32, signal) }, 0);
}
