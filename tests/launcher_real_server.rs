//! The launcher with the real server: a thousand requests across three new releases, and the
//! guides of a session across one.

#![cfg(unix)]

mod launcher_support;

use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use codescout::launcher::marker;
use launcher_support::{list_changed, signal, Client, Real, BINARY, PATIENCE};
use serde_json::{json, Value};

/// The conversation that the servers of both builds serve.
const SESSION: &str = "launcher-real-server";
/// Longer than the start of a new server and a second look after a no.
const SWAP_PATIENCE: Duration = Duration::from_secs(120);
/// The client's pause between two batches, in which the launcher finds its moment.
const PAUSE: Duration = Duration::from_millis(10);
const NOTE: &str = "the note of the project";

/// The launcher of the real binary over two builds of it. The test tells it to take a release
/// with `SIGUSR1`, as `codescout release take` does, so it waits for none of the launcher's times.
struct Run {
    real: Real,
    /// The builds and the program, beside the binary: a build holds hundreds of megabytes, and
    /// only the second one is a copy.
    bin: tempfile::TempDir,
    client: Client,
    launcher: u32,
    releases: usize,
}

impl Run {
    fn new() -> Self {
        let real = Real::new();
        std::fs::write(real.path("project/note.txt"), NOTE).unwrap();
        let bin = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        std::fs::hard_link(BINARY, bin.path().join("build-0")).unwrap();
        let second = bin.path().join("build-1");
        std::fs::copy(BINARY, &second).unwrap();
        let mut second = std::fs::OpenOptions::new()
            .append(true)
            .open(second)
            .unwrap();
        second.write_all(b"\n").unwrap();
        drop(second);
        let program = bin.path().join("codescout");
        link(&bin.path().join("build-0"), &program);
        marker::write(&real.marker(), &program, "build-0").unwrap();
        let log = std::fs::File::create(real.path("stderr")).unwrap();
        let mut command = real.start_of(&program);
        command.env("CLAUDE_CODE_SESSION_ID", SESSION).stderr(log);
        let (mut client, launcher) = Client::spawn(command);
        client.greet("claude-code");
        Self {
            real,
            bin,
            client,
            launcher,
            releases: 0,
        }
    }

    /// Puts the other build in place, marks it and tells the launcher to take it.
    fn release(&mut self) {
        self.releases += 1;
        let build = format!("build-{}", self.releases % 2);
        let program = self.bin.path().join("codescout");
        link(&self.bin.path().join(&build), &program);
        marker::write(&self.real.marker(), &program, &build).unwrap();
        signal(self.launcher, libc::SIGUSR1);
    }

    /// The next message is the `list_changed` of a swap. Nothing may be open.
    fn wait_for_swap(&mut self) {
        match self.client.next_within(SWAP_PATIENCE) {
            Some(message) => assert_eq!(message, list_changed()),
            None => {
                let said = std::fs::read_to_string(self.real.path("stderr")).unwrap();
                eprintln!("the launcher and its servers said:\n{said}");
                let status = self.status();
                panic!("no swap; status now: {}", status[0]);
            }
        }
    }

    /// The text blocks of one `workspace(action="status")`.
    fn status(&mut self) -> Vec<String> {
        let id = self.client.ask("workspace", json!({"action": "status"}));
        texts(&self.client.answer(id))
    }
}

/// Makes `target` another name of the file `source`, in one step.
fn link(source: &Path, target: &Path) {
    let staged = target.with_file_name("staged");
    std::fs::hard_link(source, &staged).unwrap();
    std::fs::rename(&staged, target).unwrap();
}

/// The text blocks of an answer that is no error.
fn texts(answer: &Value) -> Vec<String> {
    assert!(answer.get("error").is_none(), "{answer}");
    assert_ne!(answer["result"]["isError"], true, "{answer}");
    let blocks = answer["result"]["content"].as_array().unwrap();
    blocks
        .iter()
        .map(|block| block["text"].as_str().unwrap().to_string())
        .collect()
}

/// Whether one of the blocks is the line that a swapped server adds to its first result.
fn told(texts: &[String]) -> bool {
    let line = "codescout now runs ";
    texts.iter().any(|text| text.trim_start().starts_with(line))
}

fn server_pid(status: &[String]) -> u64 {
    let status: Value = serde_json::from_str(&status[0]).unwrap();
    status["server"]["pid"].as_u64().unwrap()
}

/// What the client saw so far under load.
#[derive(Default)]
struct Seen {
    swaps: usize,
    /// Results with the swap line, by the number of swaps before them.
    told: [usize; 4],
    /// The server of each status answer, a repeat left out.
    pids: Vec<u64>,
    open: BTreeSet<u64>,
}

impl Seen {
    /// Sends the next request: every fifth asks for the status, the others read the note.
    fn ask(&mut self, client: &mut Client) {
        let id = if (client.id + 1).is_multiple_of(5) {
            client.ask("workspace", json!({"action": "status"}))
        } else {
            client.ask("read_file", json!({"path": "note.txt"}))
        };
        assert!(self.open.insert(id));
    }

    /// Takes one message: a swap, or the one answer of an open request. Gives whether the
    /// answer holds the swap line.
    fn take(&mut self, message: &Value) -> Option<bool> {
        if message.get("method").is_some() {
            assert_eq!(*message, list_changed());
            self.swaps += 1;
            return None;
        }
        let id = message["id"].as_u64().unwrap();
        assert!(self.open.remove(&id), "not open: {message}");
        let texts = texts(message);
        if id.is_multiple_of(5) {
            let pid = server_pid(&texts);
            if self.pids.last() != Some(&pid) {
                self.pids.push(pid);
                assert_eq!(self.pids.len(), self.swaps + 1, "{:?}", self.pids);
            }
        } else {
            assert!(texts[0].contains(NOTE), "{message}");
        }
        let told = told(&texts);
        self.told[self.swaps] += usize::from(told);
        Some(told)
    }

    /// Right after a swap with nothing open: the first result holds the swap line, the second
    /// does not.
    fn check_the_line(&mut self, client: &mut Client) {
        for first in [true, false] {
            self.ask(client);
            let message = client.next();
            assert_eq!(self.take(&message), Some(first), "{message}");
        }
    }
}

#[test]
fn the_real_server_answers_a_thousand_requests_across_three_swaps() {
    const REQUESTS: u64 = 1000;
    const AT_ONCE: u64 = 4;
    /// A release comes after each this many requests.
    const EVERY: u64 = 200;
    /// A release that was not taken this many requests later is waited for.
    const UNDER_WAY: u64 = 160;
    let mut run = Run::new();
    let mut seen = Seen::default();
    let started = Instant::now();
    let mut released_at = started;
    let mut taken = Vec::new();
    while run.client.id < REQUESTS {
        let sent = run.client.id;
        if run.releases < 3 && sent >= (run.releases as u64 + 1) * EVERY {
            assert_eq!(seen.swaps, run.releases);
            run.release();
            released_at = Instant::now();
        }
        let swaps_before = seen.swaps;
        let mut between = false;
        if seen.swaps < run.releases && sent >= run.releases as u64 * EVERY + UNDER_WAY {
            run.wait_for_swap();
            seen.swaps += 1;
            between = true;
        } else {
            for _ in 0..AT_ONCE.min(REQUESTS - sent) {
                seen.ask(&mut run.client);
            }
            while !seen.open.is_empty() {
                let message = run.client.next();
                seen.take(&message);
            }
            if seen.swaps == swaps_before {
                if let Some(message) = run.client.next_within(PAUSE) {
                    seen.take(&message);
                    between = seen.swaps > swaps_before;
                }
            }
        }
        if seen.swaps > swaps_before {
            taken.push((released_at.elapsed(), run.client.id, between));
            if between {
                seen.check_the_line(&mut run.client);
            }
        }
    }
    let load = started.elapsed();

    assert_eq!(run.client.id, REQUESTS);
    assert_eq!(seen.swaps, 3);
    assert_eq!(seen.told, [0, 1, 1, 1]);
    let servers: BTreeSet<u64> = seen.pids.iter().copied().collect();
    assert_eq!((seen.pids.len(), servers.len()), (4, 4), "{:?}", seen.pids);

    let launcher = std::fs::read_to_string(format!("/proc/{}/status", run.launcher));
    let memory: Vec<String> = launcher
        .unwrap_or_default()
        .lines()
        .filter(|line| line.starts_with("VmRSS") || line.starts_with("RssAnon"))
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    println!("{REQUESTS} requests in {load:?}");
    for (after, at, between) in taken {
        let place = if between {
            "with nothing open"
        } else {
            "within a batch"
        };
        println!("a swap {after:?} after its release, at request {at}, {place}");
    }
    println!("launcher {} {memory:?}", run.launcher);
    println!("servers {:?}", seen.pids);

    // Nothing more comes: no request was answered twice.
    run.client.to = None;
    assert_eq!(run.client.next_within(PATIENCE), None);
    assert_eq!(run.client.ended.recv_timeout(PATIENCE), Ok(0));
}

#[test]
fn guides_are_not_sent_again_after_a_swap() {
    // A guide of the session, not of the project: a new server reminds of the latter.
    const GUIDE: &str = "get_guide('workspace-state')";
    let delivers = |texts: &[String]| texts.iter().any(|text| text.contains(GUIDE));
    let mut run = Run::new();
    // A server gives one guide per call, and the first call of a session has another one.
    let two_calls = |run: &mut Run| [run.status(), run.status()];
    let [first, second] = two_calls(&mut run);
    assert!(delivers(&second), "{second:?}");

    run.release();
    run.wait_for_swap();

    let [next, later] = two_calls(&mut run);
    assert!(told(&next), "{next:?}");
    assert_ne!(server_pid(&next), server_pid(&first));
    for texts in [next.as_slice(), later.as_slice()] {
        assert!(!delivers(texts), "{texts:?}");
    }
    println!("launcher {}", run.launcher);
    println!("servers {} {}", server_pid(&first), server_pid(&next));
    run.client.to = None;
    assert_eq!(run.client.ended.recv_timeout(PATIENCE), Ok(0));
}
