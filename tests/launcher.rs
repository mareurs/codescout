//! The release marker and the launcher, driven through the real binary with temp state.

#![cfg(unix)]

mod launcher_support;

use std::io::{PipeWriter, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use codescout::launcher::marker;
use codescout::launcher::pump::{self, Config, Times};
use launcher_support::{
    is_there, list_changed, marker_path, signal, tool_call, wait_until, Client, Place, Real,
    BINARY, PATIENCE,
};
use serde_json::{json, Value};

/// `codescout release mark <args>` with its own `PATH`, home and state folder.
fn release_mark(dir: &Path, path_dir: &Path, args: &[&str]) -> Output {
    Command::new(BINARY)
        .args(["release", "mark"])
        .args(args)
        .current_dir(dir)
        .env("PATH", path_dir)
        .env("HOME", dir)
        .env("XDG_STATE_HOME", dir.join("state"))
        .output()
        .unwrap()
}

#[test]
fn release_mark_refuses_a_binary_that_is_not_the_installed_one() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap();
    let running = Path::new(BINARY).canonicalize().unwrap();
    let path_dir = dir.join("bin");
    std::fs::create_dir(&path_dir).unwrap();

    let out = release_mark(&dir, &path_dir, &[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "nothing on PATH: {stderr}");
    assert!(stderr.contains(running.to_str().unwrap()), "{stderr}");
    assert!(!marker_path(&dir).exists());

    let installed = path_dir.join("codescout");
    std::fs::write(&installed, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&installed, std::fs::Permissions::from_mode(0o755)).unwrap();

    let out = release_mark(&dir, &path_dir, &[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains(running.to_str().unwrap()), "{stderr}");
    assert!(stderr.contains(installed.to_str().unwrap()), "{stderr}");
    assert!(!marker_path(&dir).exists());
}

#[test]
fn release_mark_marks_the_binary_that_codescout_on_the_path_resolves_to() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let path_dir = dir.join("bin");
    std::fs::create_dir(&path_dir).unwrap();
    std::os::unix::fs::symlink(BINARY, path_dir.join("codescout")).unwrap();

    for (args, git_sha) in [
        (&[][..], env!("CODESCOUT_GIT_SHA")),
        (&["--git-sha", "1a2b3c4"][..], "1a2b3c4"),
    ] {
        let out = release_mark(dir, &path_dir, args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{stderr}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            format!("marked {git_sha} as the installed release\n")
        );
        let written = marker::read(&marker_path(dir)).unwrap();
        assert_eq!(written.git_sha, git_sha);
        assert_eq!(
            written.sha256,
            marker::sha256_of(Path::new(BINARY)).unwrap()
        );
    }
}

// ---- The process loop, with a fake server as the program ----

const FAKE_SERVER: &str = include_str!("fixtures/launcher/fake_server.py");
const DIED: &str =
    "codescout ended during this call; it may have run in part, check before you repeat it";
const TOOK_OVER: &str = "codescout/tookOver";

impl Place {
    fn log_path(&self) -> PathBuf {
        self.dir.path().join("log")
    }

    /// Installs the fake server with this behaviour; `tag` makes the hash of the build its own.
    fn install(&self, behaviour: &str, tag: &str) {
        let line = "\nBEHAVIOUR = \"ok\"\n";
        assert!(FAKE_SERVER.contains(line));
        let text = FAKE_SERVER.replace(line, &format!("\nBEHAVIOUR = \"{behaviour}\"\n"));
        self.install_script(&format!("{text}# {tag}\n"));
    }

    /// Installs a build and names it in the marker.
    fn release(&self, behaviour: &str, tag: &str) {
        self.install(behaviour, tag);
        marker::write(&self.marker(), &self.program(), tag).unwrap();
    }

    fn slots(&self) -> PathBuf {
        self.dir.path().join("log.slots")
    }

    /// Puts these fields into the slot of the server with this pid.
    fn note_in_slot(&self, pid: &str, fields: Value) {
        let path = self.slots().join(format!("{pid}.json"));
        let mut slot: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        for (name, value) in fields.as_object().unwrap() {
            slot[name] = value.clone();
        }
        std::fs::write(&path, slot.to_string()).unwrap();
    }

    /// What the servers were told when they took over, without the time, which is checked here.
    fn words(&self) -> Vec<Value> {
        let words = self.requests(TOOK_OVER).into_iter().map(|request| {
            let mut word = request["params"].clone();
            let died_at = word.as_object_mut().unwrap().remove("died_at").unwrap();
            let ago = chrono::Utc::now().timestamp() - died_at.as_i64().unwrap();
            assert!((0..60).contains(&ago), "{ago}");
            word
        });
        words.collect()
    }

    fn log(&self) -> Vec<Value> {
        std::fs::read_to_string(self.log_path())
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    /// The records that the children wrote when they started.
    fn starts(&self) -> Vec<Value> {
        let mut log = self.log();
        log.retain(|record| record.get("start").is_some());
        log
    }

    fn requests(&self, method: &str) -> Vec<Value> {
        let mut log = self.log();
        log.retain(|record| record["method"] == method);
        log
    }

    fn expect_no_child(&self) {
        for start in self.starts() {
            assert!(!is_there(&start["pid"]), "a child is left: {start}");
        }
    }

    fn wait_for_starts(&self, count: usize) {
        wait_until("a child started", || self.starts().len() >= count);
    }
}

/// Short times. A test that needs another one says so.
fn times() -> Times {
    Times {
        look: Duration::from_millis(50),
        quiet: Duration::from_millis(100),
        start_limit: Duration::from_secs(15),
        keep_old: Duration::from_secs(30),
        retry: Duration::from_millis(300),
        restart_window: Duration::from_secs(60),
        take_lapse: Duration::from_secs(60),
    }
}

impl Client {
    /// Starts the launcher with the fake server and says nothing yet.
    fn launch(place: &Place, times: Times) -> Self {
        Self::launch_with(Config {
            program: place.program(),
            command: vec!["start".into()],
            args: vec!["--log".into(), place.log_path().into()],
            client_pid: 4242,
            marker: place.marker(),
            slots: place.slots(),
            times,
            restarts: 3,
        })
    }

    fn launch_with(config: Config) -> Self {
        let (launcher_in, to) = std::io::pipe().unwrap();
        let (from, launcher_out) = std::io::pipe().unwrap();
        let (launcher_wake, wake) = std::io::pipe().unwrap();
        let (end, ended) = channel();
        std::thread::spawn(move || {
            let code = pump::run(
                config,
                launcher_in.into(),
                launcher_out.into(),
                launcher_wake.into(),
            );
            let _ = end.send(code);
        });
        Self::on(to, from, wake, ended)
    }

    /// Starts the launcher and does the client's side of the greeting.
    fn greeted(place: &Place, times: Times) -> Self {
        Self::greeted_as("claude-code", place, times)
    }

    fn greeted_as(name: &str, place: &Place, times: Times) -> Self {
        let mut client = Self::launch(place, times);
        client.greet(name);
        client
    }

    fn pid(&mut self) -> String {
        self.call("pid", json!({}))
    }

    /// No line comes for this time.
    fn expect_silence(&mut self, millis: u64) {
        assert_eq!(self.next_within(Duration::from_millis(millis)), None);
    }

    fn signal(&mut self, signal: i32) {
        self.wake.write_all(&[signal as u8]).unwrap();
    }

    /// The exit code of the launcher, once no child of it is left.
    fn end(self, place: &Place) -> i32 {
        let code = self.ended.recv_timeout(PATIENCE).expect("still running");
        place.expect_no_child();
        code
    }

    /// Closes the launcher's input and gives its exit code.
    fn close(mut self, place: &Place) -> i32 {
        self.to = None;
        self.end(place)
    }
}

fn died(id: u64) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": DIED}})
}

#[test]
fn a_release_is_taken_between_two_requests() {
    let place = Place::new();
    place.release("ok", "a");
    std::fs::write(place.dir.path().join("log.session"), "after-clear").unwrap();
    let mut client = Client::greeted(&place, times());
    let old = client.pid();
    place.release("ok", "b");
    client.expect_list_changed();
    let new = client.pid();
    assert_ne!(new, old);
    client.expect_silence(300);
    assert!(client.heard.is_empty(), "{:?}", client.heard);

    let starts = place.starts();
    assert_eq!(starts.len(), 2);
    let log = place.log_path();
    let log = log.to_str().unwrap();
    let first = json!(["start", "--launched-by", "4242", "--log", log]);
    assert_eq!(starts[0]["start"], first);
    let at = starts[1]["start"][4].as_str().unwrap();
    let second = json!([
        "start",
        "--launched-by",
        "4242",
        "--swapped-at",
        at,
        "--log",
        log
    ]);
    assert_eq!(starts[1]["start"], second);
    let at: i64 = at.parse().unwrap();
    assert!((chrono::Utc::now().timestamp() - at).abs() < 60, "{at}");
    assert_eq!(starts[1]["session"], "after-clear");
    assert_eq!(client.close(&place), 0);
}

#[test]
fn with_no_new_release_the_child_stays() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    let pid = client.pid();
    // The same build again, with a new time in the marker.
    place.release("ok", "a");
    client.expect_silence(600);
    assert_eq!(client.pid(), pid);
    assert_eq!(place.requests("codescout/swapReady").len(), 0);
    client.close(&place);
}

#[test]
fn a_binary_that_the_marker_does_not_name_is_not_taken() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    let pid = client.pid();
    place.install("ok", "c");
    let another = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/launcher");
    marker::write(&place.marker(), &another.join("fake_server.py"), "b").unwrap();
    client.expect_silence(600);
    assert_eq!(client.pid(), pid);
    assert_eq!(place.starts().len(), 1);
    assert_eq!(place.requests("codescout/swapReady").len(), 1);
    // A marker that names it: now it is taken.
    marker::write(&place.marker(), &place.program(), "c").unwrap();
    client.expect_list_changed();
    assert_ne!(client.pid(), pid);
    client.close(&place);
}

#[test]
fn requests_across_three_swaps_get_one_answer_each() {
    let place = Place::new();
    place.release("ok", "0");
    let short = Times {
        quiet: Duration::ZERO,
        ..times()
    };
    let mut client = Client::greeted(&place, short);
    let mut swaps = 0;
    for batch in 0..250 {
        // A release at 50, 100 and 150; when it was not taken under way, wait for it at 90,
        // 140 and 190.
        let (round, step) = (batch / 50, batch % 50);
        if (1..=3).contains(&round) && step == 0 {
            place.release("ok", &round.to_string());
        }
        if (1..=3).contains(&round) && step == 40 && swaps < round {
            client.expect_list_changed();
            swaps += 1;
        }
        let mut open: Vec<u64> = (0..4)
            .map(|n| client.ask("echo", json!({"text": format!("{batch}-{n}")})))
            .collect();
        while !open.is_empty() {
            let message = client.next();
            if message == list_changed() {
                swaps += 1;
                continue;
            }
            let id = message["id"].as_u64().unwrap();
            let at = open.iter().position(|open| *open == id);
            open.remove(at.unwrap_or_else(|| panic!("not open: {message}")));
            let text = format!("{batch}-{}", (id - 1) % 4);
            assert_eq!(message["result"]["content"][0]["text"], text, "{message}");
        }
    }
    client.expect_silence(300);
    assert_eq!(swaps, 3);
    assert_eq!(client.close(&place), 0);

    assert_eq!(place.starts().len(), 4);
    let calls = place.requests("tools/call");
    let mut ids: Vec<u64> = calls.iter().map(|r| r["id"].as_u64().unwrap()).collect();
    ids.sort_unstable();
    assert_eq!(ids, (1..=1000).collect::<Vec<u64>>());
}

#[test]
fn a_big_request_and_a_big_answer_at_once_do_not_block() {
    const SIZE: usize = 4 << 20;
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    // The server answers the first request while the launcher holds the second one for it, and
    // the client reads nothing before it has written both.
    let args = json!({"bytes": SIZE, "text": "y".repeat(SIZE)});
    let both = format!(
        "{}\n{}\n",
        tool_call(1, "big", args.clone()),
        tool_call(2, "big", args)
    );
    let mut to = client.to.take().unwrap();
    let (written, wait) = channel();
    std::thread::spawn(move || {
        to.write_all(both.as_bytes()).unwrap();
        written.send(to).unwrap();
    });
    client.to = Some(wait.recv_timeout(PATIENCE).expect("the writes block"));
    for id in 1..=2 {
        let answer = client.answer(id);
        let text = answer["result"]["content"][0]["text"].as_str().unwrap();
        assert_eq!(text.len(), SIZE);
    }
    client.close(&place);
}

/// The new server of this behaviour is started twice and never taken.
fn is_dropped(behaviour: &str, times: Times) {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times);
    let pid = client.pid();
    place.release(behaviour, "b");
    place.wait_for_starts(2);
    assert_eq!(client.pid(), pid);
    let first = Instant::now();
    place.wait_for_starts(3);
    assert!(first.elapsed() >= Duration::from_millis(200), "no pause");
    client.expect_silence(1500);
    let starts = place.starts();
    assert_eq!(starts.len(), 3);
    assert_eq!(client.pid(), pid);
    wait_until("the dropped servers ended", || {
        !starts[1..].iter().any(|start| is_there(&start["pid"]))
    });
    assert_eq!(client.close(&place), 0);
}

#[test]
fn a_new_server_that_exits_is_dropped() {
    is_dropped("exit_at_start", times());
}

#[test]
fn a_new_server_that_hangs_is_dropped() {
    is_dropped("hang", short_start());
}

#[test]
fn a_new_server_that_has_no_tools_is_dropped() {
    is_dropped("no_tools", short_start());
}

fn short_start() -> Times {
    Times {
        start_limit: Duration::from_millis(700),
        ..times()
    }
}

#[test]
fn a_binary_replaced_during_the_start_is_dropped() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    let pid = client.pid();
    place.release("slow_start", "b");
    place.wait_for_starts(2);
    place.install("ok", "c");
    client.expect_silence(2000);
    assert_eq!(client.pid(), pid);
    assert_eq!(place.requests("tools/list").len(), 1);
    assert_eq!(place.starts().len(), 2);
    client.close(&place);
}

#[test]
fn a_new_server_that_dies_soon_gives_the_session_back_to_the_old_one() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    let old = client.pid();
    place.release("die_after_5_calls", "b");
    // The build is tried a second time after `retry`, and then no more.
    for _ in 0..2 {
        client.expect_list_changed();
        for _ in 0..4 {
            assert_ne!(client.pid(), old);
        }
        let id = client.ask("die", json!({}));
        assert_eq!(client.next(), died(id));
        client.expect_list_changed();
        assert_eq!(client.pid(), old);
    }
    client.expect_silence(1000);
    assert_eq!(client.pid(), old);
    assert_eq!(place.starts().len(), 3);
    // Another build starts fresh.
    place.release("ok", "c");
    client.expect_list_changed();
    assert_ne!(client.pid(), old);
    assert_eq!(client.close(&place), 0);
}

#[test]
fn only_the_last_old_server_is_kept() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    let first = client.pid();
    place.release("ok", "b");
    client.expect_list_changed();
    let second = client.pid();
    place.release("ok", "c");
    client.expect_list_changed();
    let pid: i32 = first.parse().unwrap();
    // SAFETY: signal 0 only asks whether the process is there.
    wait_until(
        "the first server ended",
        || unsafe { libc::kill(pid, 0) } != 0,
    );
    let open = client.ask("die", json!({}));
    assert_eq!(client.next(), died(open));
    client.expect_list_changed();
    assert_eq!(client.pid(), second);
    client.close(&place);
}

#[test]
fn a_newer_release_replaces_one_that_is_starting() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    place.release("hang", "b");
    place.wait_for_starts(2);
    let since = Instant::now();
    place.release("ok", "c");
    client.expect_list_changed();
    assert!(since.elapsed() < times().start_limit / 2);
    client.close(&place);
}

#[test]
fn a_server_that_dies_later_is_started_again_and_the_open_call_gets_an_error() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    let old = client.pid();
    let open = client.ask("die", json!({"signal": 9}));
    assert_eq!(client.next(), died(open));
    // Sent while no server is there: held, and answered in order by the new one.
    let first = client.ask("pid", json!({}));
    let second = client.ask("echo", json!({"text": "held"}));
    client.expect_list_changed();
    let new = client.answer(first);
    assert_ne!(new["result"]["content"][0]["text"], *old);
    let answer = client.answer(second);
    assert_eq!(answer["result"]["content"][0]["text"], "held");
    assert_eq!(place.requests("tools/call").len(), 4);
    assert_eq!(client.close(&place), 0);
}

#[test]
fn a_server_that_dies_after_the_time_of_the_old_one_is_started_again() {
    let place = Place::new();
    place.release("ok", "a");
    let short = Times {
        keep_old: Duration::from_millis(100),
        ..times()
    };
    let mut client = Client::greeted(&place, short);
    let old = client.pid();
    place.release("ok", "b");
    client.expect_list_changed();
    let taken = client.pid();
    let pid: i32 = old.parse().unwrap();
    // SAFETY: signal 0 only asks whether the process is there.
    wait_until(
        "the old server ended",
        || unsafe { libc::kill(pid, 0) } != 0,
    );
    let open = client.ask("die", json!({}));
    assert_eq!(client.next(), died(open));
    client.expect_list_changed();
    let again = client.pid();
    assert!(again != old && again != taken);
    client.close(&place);
}

#[test]
fn a_restart_waits_for_a_program_that_is_not_there() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    std::fs::remove_file(place.program()).unwrap();
    let open = client.ask("die", json!({}));
    assert_eq!(client.next(), died(open));
    client.expect_silence(300);
    place.install("ok", "a");
    client.expect_list_changed();
    client.pid();
    client.close(&place);
}

#[test]
fn the_fourth_death_in_the_window_ends_the_launcher() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    for _ in 0..3 {
        let id = client.ask("die", json!({}));
        assert_eq!(client.next(), died(id));
        client.expect_list_changed();
    }
    client.ask("die", json!({"code": 7}));
    assert_eq!(client.end(&place), 7);
    assert_eq!(place.starts().len(), 4);
}

#[test]
fn restarts_that_fail_count_as_deaths() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    place.install("exit_at_start", "b");
    let open = client.ask("die", json!({}));
    assert_eq!(client.next(), died(open));
    assert_eq!(client.end(&place), 3);
    assert_eq!(place.starts().len(), 4);
}

#[test]
fn deaths_outside_the_window_do_not_count() {
    let place = Place::new();
    place.release("ok", "a");
    let short = Times {
        restart_window: Duration::ZERO,
        ..times()
    };
    let mut client = Client::greeted(&place, short);
    for _ in 0..5 {
        let id = client.ask("die", json!({}));
        assert_eq!(client.next(), died(id));
        client.expect_list_changed();
    }
    assert_eq!(client.close(&place), 0);
}

// ---- What the server that takes over is told ----

/// Kills the current server and sends two calls at once. A server that was told first answers
/// both; gives its pid.
fn die_and_go_on(place: &Place, client: &mut Client) -> String {
    let open = client.ask("die", json!({"signal": 9}));
    assert_eq!(client.next(), died(open));
    let first = client.ask("pid", json!({}));
    let second = client.ask("echo", json!({"text": "held"}));
    client.expect_list_changed();
    let pid = client.answer(first)["result"]["content"][0]["text"].clone();
    let held = client.answer(second);
    assert_eq!(held["result"]["content"][0]["text"], "held");
    let log = place.log();
    let told = log.iter().rposition(|record| record.get("told").is_some());
    let asked = |id: u64| {
        let is = |record: &Value| record["method"] == "tools/call" && record["id"] == id;
        log.iter().position(is)
    };
    assert!(told.is_some() && told < asked(first) && told < asked(second));
    pid.as_str().unwrap().to_string()
}

#[test]
fn a_server_that_is_started_again_is_told_before_it_gets_a_line_of_the_client() {
    let place = Place::new();
    place.release("slow_word", "a");
    let mut client = Client::greeted(&place, times());
    let first = client.pid();
    place.note_in_slot(&first, json!({"moved": {"to": "/b"}}));
    let second = die_and_go_on(&place, &mut client);
    assert_ne!(second, first);
    // This one said nothing of a project.
    die_and_go_on(&place, &mut client);
    let words = [
        json!({"served_before": false, "moved": {"to": "/b"}}),
        json!({"served_before": false}),
    ];
    assert_eq!(place.words(), words);
    assert_eq!(client.close(&place), 0);
}

#[test]
fn a_server_killed_in_taking_hands_the_same_word_and_held_calls_to_the_third() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    let first = client.pid();
    place.note_in_slot(
        &first,
        json!({"moved": {"to": "/b/api"}, "moved_workspace": "/b"}),
    );
    // Make the second server die as soon as it receives `codescout/tookOver` (while in `Taking`).
    std::fs::write(place.dir.path().join("log.die_on_word"), "").unwrap();

    let open = client.ask("die", json!({"signal": 9}));
    assert_eq!(client.next(), died(open));
    let first_held = client.ask("pid", json!({}));
    let second_held = client.ask("echo", json!({"text": "held-once"}));

    // Both the second server (which dies in Taking) and the third emit `list_changed`.
    let mut answers = std::collections::HashMap::new();
    while answers.len() < 2 {
        let message = client.next();
        if message == list_changed() {
            continue;
        }
        let id = message["id"].as_u64().unwrap();
        assert!(
            answers.insert(id, message).is_none(),
            "duplicate answer for {id}"
        );
    }
    let third_pid: u64 = answers[&first_held]["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(
        answers[&second_held]["result"]["content"][0]["text"],
        "held-once"
    );
    client.expect_silence(300);

    let starts = place.starts();
    assert_eq!(starts.len(), 3, "{starts:?}");
    assert_eq!(starts[2]["pid"], third_pid);
    let expected_word = json!({
        "served_before": false,
        "moved": {"to": "/b/api"},
        "moved_workspace": "/b",
    });
    assert_eq!(place.words(), [expected_word.clone(), expected_word]);
    // Held calls were only delivered once — to the third server, never to the second.
    let held_calls: Vec<Value> = place
        .requests("tools/call")
        .into_iter()
        .filter(|r| r["id"] == first_held || r["id"] == second_held)
        .collect();
    assert_eq!(held_calls.len(), 2, "{held_calls:?}");
    assert!(
        held_calls.iter().all(|r| r["pid"] == third_pid),
        "{held_calls:?}"
    );
    assert_eq!(client.close(&place), 0);
}

#[test]
fn an_old_server_that_takes_over_again_is_told_before_it_gets_a_line_of_the_client() {
    let place = Place::new();
    place.release("slow_word", "a");
    let mut client = Client::greeted(&place, times());
    let old = client.pid();
    place.release("ok", "b");
    client.expect_list_changed();
    let new = client.pid();
    place.note_in_slot(&new, json!({"moved": {"to": "/b"}}));
    assert_eq!(die_and_go_on(&place, &mut client), old);
    let word = json!({"served_before": true, "moved": {"to": "/b"}});
    assert_eq!(place.words(), [word]);
    client.close(&place);
}

#[test]
fn a_new_server_that_takes_over_from_a_dead_one_is_told_before_it_gets_a_line_of_the_client() {
    let place = Place::new();
    let busy = place.dir.path().join("log.busy");
    place.release("busy", "a");
    let mut client = Client::greeted(&place, times());
    let first = client.pid();
    place.release("slow_start", "b");
    place.wait_for_starts(2);
    std::fs::write(&busy, "").unwrap();
    place.note_in_slot(&first, json!({"moved": {"to": "/b"}}));
    let next = place.starts()[1]["pid"].to_string();
    assert_eq!(die_and_go_on(&place, &mut client), next);
    let word = json!({"served_before": false, "moved": {"to": "/b"}});
    assert_eq!(place.words(), [word]);
    assert_eq!(place.starts().len(), 2);
    client.close(&place);
}

#[test]
fn a_server_without_a_slot_leaves_its_project_not_known() {
    for text in [
        None,
        Some("{\"pid\": 1"),
        Some("{\"moved\": \"to the left\"}"),
    ] {
        let place = Place::new();
        place.release("ok", "a");
        let mut client = Client::greeted(&place, times());
        let slot = place.slots().join(format!("{}.json", client.pid()));
        match text {
            None => std::fs::remove_file(slot).unwrap(),
            Some(text) => std::fs::write(slot, text).unwrap(),
        }
        die_and_go_on(&place, &mut client);
        let word = json!({"served_before": false, "moved": "not_known"});
        assert_eq!(place.words(), [word], "{text:?}");
        client.close(&place);
    }
}

/// `no_word` answers the request with an error; `late_word` answers after the time limit, and
/// that answer reaches nobody.
#[test]
fn a_server_that_does_not_take_the_word_serves_and_the_held_calls_are_refused() {
    for behaviour in ["no_word", "late_word"] {
        let place = Place::new();
        place.release(behaviour, "a");
        let short = Times {
            start_limit: Duration::from_secs(3),
            ..times()
        };
        let mut client = Client::greeted(&place, short);
        let first = client.pid();
        place.note_in_slot(&first, json!({"moved": {"to": "/b"}}));
        let calls = place.requests("tools/call").len();
        let open = client.ask("die", json!({}));
        assert_eq!(client.next(), died(open));
        let refused = [
            client.ask("pid", json!({})),
            client.ask("echo", json!({"text": "held"})),
        ];
        let list = json!({"jsonrpc": "2.0", "id": "list", "method": "tools/list"});
        client.send(&list);
        client.expect_list_changed();
        for id in refused {
            let answer = client.answer(id);
            let text = answer["error"]["message"].as_str().unwrap();
            for part in [
                "codescout ended unexpectedly at ",
                "The active project was /b and can be another one now, so this call was not run.",
                "Call workspace(action=\"activate\", path=\"/b\")",
            ] {
                assert!(text.contains(part), "{behaviour}: {text}");
            }
        }
        let listed = client.next();
        assert_eq!(listed["id"], "list");
        assert!(listed["result"]["tools"].is_array(), "{listed}");
        // Only the call that killed the first server was run.
        assert_eq!(place.requests("tools/call").len(), calls + 1);
        let second = client.pid();
        assert_ne!(second, first);
        client.expect_silence(1500);

        // This server could not say in its slot that the project is lost: the launcher still
        // knows.
        client.ask("die", json!({}));
        client.next();
        client.expect_list_changed();
        wait_until("the third server was told", || place.words().len() == 2);
        let word = json!({"served_before": false, "moved": {"to": "/b"}});
        assert_eq!(place.words(), [word.clone(), word], "{behaviour}");
        client.close(&place);
    }
}

#[test]
fn a_server_that_does_not_know_the_word_gets_the_held_calls_when_the_project_did_not_move() {
    let place = Place::new();
    place.release("no_word", "a");
    let mut client = Client::greeted(&place, times());
    let open = client.ask("die", json!({}));
    assert_eq!(client.next(), died(open));
    let held = client.ask("echo", json!({"text": "held"}));
    client.expect_list_changed();
    let answer = client.answer(held);
    assert_eq!(answer["result"]["content"][0]["text"], "held");
    client.close(&place);
}

#[test]
fn a_server_that_is_started_again_gets_the_session_of_the_dead_one() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    let first = client.pid();
    place.note_in_slot(&first, json!({"session": "after-clear"}));
    let second = die_and_go_on(&place, &mut client);
    assert_eq!(place.starts()[1]["session"], "after-clear");

    // A new server that was started for a session that has ended since does not take over.
    place.release("slow_start", "b");
    place.wait_for_starts(3);
    assert_eq!(place.starts()[2]["session"], "fake-session");
    place.note_in_slot(&second, json!({"session": "after-another-clear"}));
    let third = die_and_go_on(&place, &mut client);
    let starts = place.starts();
    assert_eq!(starts.len(), 4);
    assert_eq!(starts[3]["session"], "after-another-clear");
    assert_eq!(starts[3]["pid"].to_string(), third);
    client.close(&place);
}

#[test]
fn a_server_that_ends_before_its_first_answer_ends_the_launcher() {
    let place = Place::new();
    place.release("exit_at_start", "a");
    let client = Client::launch(&place, times());
    assert_eq!(client.end(&place), 3);
    assert_eq!(place.starts().len(), 1);
}

#[test]
fn a_program_that_cannot_start_ends_the_launcher() {
    let place = Place::new();
    let client = Client::launch(&place, times());
    assert_eq!(client.end(&place), 1);
}

#[test]
fn a_busy_server_delays_the_swap() {
    let place = Place::new();
    let busy = place.dir.path().join("log.busy");
    std::fs::write(&busy, "").unwrap();
    place.release("busy", "a");
    let mut client = Client::greeted(&place, times());
    let pid = client.pid();
    let since = Instant::now();
    place.release("ok", "b");
    wait_until("the server was asked twice", || {
        place.requests("codescout/swapReady").len() >= 2
    });
    client.expect_silence(500);
    // One question per look (50 ms), not one per step of the loop.
    let asked = place.requests("codescout/swapReady").len();
    assert!(
        asked as u128 <= since.elapsed().as_millis() / 50 + 1,
        "{asked}"
    );
    assert_eq!(client.pid(), pid);
    assert_eq!(place.starts().len(), 1);
    std::fs::remove_file(&busy).unwrap();
    client.expect_list_changed();
    assert_ne!(client.pid(), pid);
    client.close(&place);
}

#[test]
fn a_server_that_gets_busy_during_the_start_delays_the_swap() {
    let place = Place::new();
    let busy = place.dir.path().join("log.busy");
    place.release("busy", "a");
    let mut client = Client::greeted(&place, times());
    place.release("slow_start", "b");
    place.wait_for_starts(2);
    std::fs::write(&busy, "").unwrap();
    client.expect_silence(1800);
    std::fs::remove_file(&busy).unwrap();
    client.expect_list_changed();
    assert_eq!(place.starts().len(), 2);
    client.close(&place);
}

#[test]
fn a_new_session_id_during_the_start_is_what_the_new_server_gets() {
    let place = Place::new();
    let session = place.dir.path().join("log.session");
    std::fs::write(&session, "one").unwrap();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    place.release("slow_start", "b");
    place.wait_for_starts(2);
    std::fs::write(&session, "two").unwrap();
    client.expect_list_changed();
    let pid: i64 = client.pid().parse().unwrap();
    let starts = place.starts();
    let current = starts.iter().find(|start| start["pid"] == pid);
    assert_eq!(current.unwrap()["session"], "two");
    client.close(&place);
}

#[test]
fn a_call_in_flight_delays_the_swap() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    let id = client.ask("sleep", json!({"seconds": 1}));
    place.release("ok", "b");
    assert_eq!(client.next()["id"], id);
    assert_eq!(place.starts().len(), 1);
    client.expect_list_changed();
    client.close(&place);
}

#[test]
fn the_quiet_time_counts_from_the_answer() {
    let place = Place::new();
    place.release("ok", "a");
    let longer = Times {
        quiet: Duration::from_millis(900),
        ..times()
    };
    let mut client = Client::greeted(&place, longer);
    let open = client.ask("sleep", json!({"seconds": 1.2}));
    place.release("ok", "b");
    client.answer(open);
    client.expect_silence(600);
    assert_eq!(place.starts().len(), 1);
    client.expect_list_changed();
    client.close(&place);
}

#[test]
fn the_quiet_time_holds_for_a_new_server_that_waits() {
    let place = Place::new();
    place.release("ok", "a");
    let longer = Times {
        quiet: Duration::from_millis(900),
        ..times()
    };
    let mut client = Client::greeted(&place, longer);
    place.release("slow_start", "b");
    place.wait_for_starts(2);
    // Longer than the start, so that the new server waits when the answer comes.
    let open = client.ask("sleep", json!({"seconds": 1.5}));
    assert_eq!(client.next()["id"], open);
    assert_eq!(place.requests("tools/list").len(), 1);
    client.expect_silence(600);
    client.expect_list_changed();
    assert_eq!(place.starts().len(), 2);
    client.close(&place);
}

#[test]
fn a_yes_from_before_a_call_does_not_count() {
    let place = Place::new();
    place.release("slow_yes", "a");
    let mut client = Client::greeted(&place, times());
    let asked = || place.requests("codescout/swapReady").len();
    // Slow, so that the question before the change comes well after the start.
    place.release("slow_start", "b");
    wait_until("the server was asked", || asked() == 1);
    client.pid();
    place.wait_for_starts(2);
    assert_eq!(asked(), 2);
    client.expect_list_changed();
    client.close(&place);
}

#[test]
fn a_call_during_the_start_delays_the_swap() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    place.release("slow_start", "b");
    place.wait_for_starts(2);
    let id = client.ask("sleep", json!({"seconds": 2}));
    assert_eq!(client.next()["id"], id);
    client.expect_list_changed();
    client.close(&place);
}

#[test]
fn half_a_request_goes_whole_to_the_new_server() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    let old = client.pid();
    client.id += 1;
    let request = format!("{}\n", tool_call(client.id, "pid", json!({})));
    let (head, tail) = request.split_at(20);
    client.send_bytes(head.as_bytes());
    place.release("ok", "b");
    client.expect_list_changed();
    client.send_bytes(tail.as_bytes());
    let answer = client.answer(client.id);
    assert_ne!(answer["result"]["content"][0]["text"], *old);
    client.close(&place);
}

#[test]
fn what_the_old_server_still_writes_reaches_nobody() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    client.call("late", json!({"seconds": 1.5}));
    place.release("ok", "b");
    client.expect_list_changed();
    client.expect_silence(2000);
    client.close(&place);
}

#[test]
fn an_old_server_that_ends_by_itself_does_not_matter() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    client.call("end_later", json!({"seconds": 1.5}));
    place.release("ok", "b");
    client.expect_list_changed();
    let old = &place.starts()[0]["pid"];
    assert!(is_there(old), "it ended before the swap");
    wait_until("the old server ended", || !is_there(old));
    client.expect_silence(200);
    client.pid();
    assert_eq!(place.starts().len(), 2);
    assert_eq!(client.close(&place), 0);
}

#[test]
fn a_client_that_did_not_say_initialized_is_not_swapped() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::launch(&place, times());
    client.initialize("claude-code");
    client.answer(0);
    place.release("ok", "b");
    client.expect_silence(600);
    assert_eq!(place.requests("codescout/swapReady").len(), 0);
    client.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    client.expect_list_changed();
    client.close(&place);
}

#[test]
fn another_client_is_not_swapped() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted_as("other", &place, times());
    let pid = client.pid();
    place.release("ok", "b");
    client.signal(libc::SIGUSR1);
    client.expect_silence(600);
    assert_eq!(client.pid(), pid);
    assert_eq!(place.requests("codescout/swapReady").len(), 0);
    client.close(&place);
}

#[test]
fn antigravity_and_codex_clients_swap_without_injecting_claude_session_id() {
    for (discover_id, init_id, client_name) in [
        (0u64, 1u64, "codex-mcp-client"),
        (1u64, 2u64, "antigravity-client"),
    ] {
        let place = Place::new();
        place.release("ok", "a");
        // Simulate a server reporting a session in swapReady (or inherited from a Claude shell):
        // the launcher must NOT export CLAUDE_CODE_SESSION_ID to non-Claude children.
        std::fs::write(
            place.dir.path().join("log.session"),
            "leaked-claude-session",
        )
        .unwrap();
        let mut client = Client::launch(&place, times());

        // Real Agy and Codex handshakes send `server/discover` before `initialize`.
        client.send(&json!({"jsonrpc": "2.0", "id": discover_id, "method": "server/discover"}));
        let discover_reply = client.answer(discover_id);
        assert!(discover_reply.get("error").is_some(), "{discover_reply}");

        let params = json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": client_name, "version": "1.0.0"}
        });
        client.send(
            &json!({"jsonrpc": "2.0", "id": init_id, "method": "initialize", "params": params}),
        );
        assert!(client.answer(init_id)["result"].is_object());
        client.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        client.id = init_id;

        let old = client.pid();
        place.release("ok", "b");
        client.signal(libc::SIGUSR1);
        client.expect_list_changed();
        let new = client.pid();
        assert_ne!(new, old, "{client_name} did not swap");

        let starts = place.starts();
        assert_eq!(starts.len(), 2, "{client_name}");
        assert_ne!(
            starts[1]["session"], "leaked-claude-session",
            "{client_name} must not receive launcher-injected CLAUDE_CODE_SESSION_ID"
        );
        assert_eq!(
            starts[1]["session"], starts[0]["session"],
            "{client_name} child env must not gain CLAUDE_CODE_SESSION_ID on swap"
        );
        assert_eq!(client.close(&place), 0);
    }
}

#[test]
fn antigravity_and_codex_restart_after_death_does_not_inject_claude_session_id() {
    for client_name in ["codex-mcp-client", "antigravity-client"] {
        let place = Place::new();
        place.release("ok", "a");
        std::fs::write(
            place.dir.path().join("log.session"),
            "leaked-claude-session",
        )
        .unwrap();
        let mut client = Client::greeted_as(client_name, &place, times());
        let first = client.pid();
        // Even if the dead child's slot holds a session string, restart must not inject
        // CLAUDE_CODE_SESSION_ID into non-Claude children.
        place.note_in_slot(&first, json!({"session": "leaked-claude-session"}));
        let open = client.ask("die", json!({"signal": 9}));
        assert_eq!(client.next(), died(open));
        client.expect_list_changed();
        let second = client.pid();
        assert_ne!(second, first, "{client_name} did not restart");

        let starts = place.starts();
        assert_eq!(starts.len(), 2, "{client_name}");
        assert_ne!(
            starts[1]["session"], "leaked-claude-session",
            "{client_name} must not receive launcher-injected CLAUDE_CODE_SESSION_ID on restart"
        );
        assert_eq!(
            starts[1]["session"], starts[0]["session"],
            "{client_name} child env must not gain CLAUDE_CODE_SESSION_ID on restart"
        );
        assert_eq!(client.close(&place), 0);
    }
}

#[test]
fn take_skips_the_quiet_time() {
    let place = Place::new();
    place.release("ok", "a");
    let long = Times {
        quiet: Duration::from_secs(600),
        ..times()
    };
    let mut client = Client::greeted(&place, long);
    let pid = client.pid();
    place.release("ok", "b");
    client.expect_silence(400);
    client.signal(libc::SIGUSR1);
    client.expect_list_changed();
    assert_ne!(client.pid(), pid);
    // It counts for one swap.
    place.release("ok", "c");
    client.expect_silence(400);
    client.close(&place);
}

#[test]
fn take_does_not_skip_the_no_of_a_busy_server() {
    let place = Place::new();
    let busy = place.dir.path().join("log.busy");
    std::fs::write(&busy, "").unwrap();
    place.release("busy", "a");
    let long = Times {
        quiet: Duration::from_secs(600),
        ..times()
    };
    let mut client = Client::greeted(&place, long);
    place.release("ok", "b");
    client.signal(libc::SIGUSR1);
    wait_until("the server was asked twice", || {
        place.requests("codescout/swapReady").len() >= 2
    });
    client.expect_silence(400);
    assert_eq!(place.starts().len(), 1);
    // The request still holds when the server is free.
    std::fs::remove_file(&busy).unwrap();
    client.expect_list_changed();
    client.close(&place);
}

#[test]
fn take_looks_at_the_marker_at_once() {
    let place = Place::new();
    place.release("ok", "a");
    let long = Times {
        look: Duration::from_secs(600),
        ..times()
    };
    let mut client = Client::greeted(&place, long);
    place.release("ok", "b");
    client.expect_silence(400);
    client.signal(libc::SIGUSR1);
    client.expect_list_changed();
    client.close(&place);
}

#[test]
fn take_waits_for_the_open_call_and_lapses() {
    let place = Place::new();
    place.release("ok", "a");
    let long = Times {
        quiet: Duration::from_secs(600),
        take_lapse: Duration::from_millis(500),
        ..times()
    };
    let mut client = Client::greeted(&place, long);
    let open = client.ask("sleep", json!({"seconds": 1}));
    place.release("ok", "b");
    client.signal(libc::SIGUSR1);
    client.answer(open);
    client.expect_silence(500);
    assert_eq!(place.requests("codescout/swapReady").len(), 0);
    let open = client.ask("sleep", json!({"seconds": 0.2}));
    client.signal(libc::SIGUSR1);
    assert_eq!(client.next()["id"], open);
    client.expect_list_changed();
    client.close(&place);
}

#[test]
fn a_server_that_ends_with_code_0_ends_the_launcher() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    client.ask("die", json!({"code": 0}));
    assert_eq!(client.end(&place), 0);
    assert_eq!(place.starts().len(), 1);

    // The same after a swap, with the old server still there.
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    place.release("ok", "b");
    client.expect_list_changed();
    client.ask("die", json!({"code": 0}));
    assert_eq!(client.end(&place), 0);
    assert_eq!(place.starts().len(), 2);
}

#[test]
fn an_answer_written_right_before_the_death_is_the_only_one() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    // The orphan holds the server's stdout open, so its end of file does not come in time.
    let args = json!({"answer_first": true, "orphan_seconds": 5});
    let asked = Instant::now();
    assert_eq!(client.call("die", args), "dying");
    client.expect_list_changed();
    assert!(asked.elapsed() < Duration::from_secs(4));
    client.pid();
    client.expect_silence(100);
    client.close(&place);
}

/// A launcher with three children: the current one, the old one and a new one that hangs.
fn with_three_children(place: &Place) -> Client {
    place.release("ok", "a");
    let mut client = Client::greeted(place, times());
    place.release("ok", "b");
    client.expect_list_changed();
    place.release("hang", "c");
    place.wait_for_starts(3);
    client
}

#[test]
fn the_client_closing_ends_every_child() {
    let place = Place::new();
    let client = with_three_children(&place);
    assert_eq!(client.close(&place), 0);
}

#[test]
fn requests_right_before_the_client_closes_are_answered() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    let first = client.ask("sleep", json!({"seconds": 0.3}));
    // The last line has no end.
    let second = first + 1;
    let last = tool_call(second, "echo", json!({"text": "last"})).to_string();
    client.send_bytes(last.as_bytes());
    client.to = None;
    client.answer(first);
    client.answer(second);
    assert_eq!(client.end(&place), 0);
}

#[test]
fn a_client_that_no_longer_reads_ends_every_child() {
    let place = Place::new();
    let mut client = with_three_children(&place);
    let (from, _) = std::io::pipe().unwrap();
    client.from = from;
    // More than one request: a child of another test, forked at that moment, can hold the
    // reading end until it runs its program, and a write succeeds until then.
    let end = Instant::now() + PATIENCE;
    let code = loop {
        assert!(Instant::now() < end, "still running");
        let request = tool_call(1, "pid", json!({}));
        let _ = writeln!(client.to.as_mut().unwrap(), "{request}");
        if let Ok(code) = client.ended.recv_timeout(Duration::from_millis(50)) {
            break code;
        }
    };
    assert_eq!(code, 0);
    place.expect_no_child();
}

#[test]
fn a_stop_signal_ends_every_child() {
    let place = Place::new();
    let mut client = with_three_children(&place);
    client.ask("sleep", json!({"seconds": 60}));
    client.signal(libc::SIGTERM);
    // The fake server has no handler: the signal ends it.
    assert_eq!(client.end(&place), 1);
}

/// Set in the process that `with_stderr` starts.
const IN_CHILD: &str = "LAUNCHER_TEST_IN_CHILD";

/// Runs the test `name` of this file again, alone in a process with this stderr. Without
/// `--nocapture` the test harness would keep the messages of the launcher from it.
fn with_stderr(name: &str, stderr: PipeWriter) {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(IN_CHILD, "1")
        .stdout(std::process::Stdio::null())
        .stderr(stderr)
        .spawn()
        .unwrap();
    // Longer than the child's own patience, so that its failure is not taken for a hang.
    let end = Instant::now() + 2 * PATIENCE;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > end {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("the launcher hangs");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(status.success(), "{status}");
}

/// The launcher says that it dropped a new server, and goes on.
fn drops_a_new_server() {
    let place = Place::new();
    place.release("ok", "a");
    let mut client = Client::greeted(&place, times());
    let pid = client.pid();
    place.release("exit_at_start", "b");
    place.wait_for_starts(3);
    client.expect_silence(200);
    assert_eq!(client.pid(), pid);
    assert_eq!(client.close(&place), 0);
}

#[test]
fn a_closed_stderr_does_not_end_the_launcher() {
    if std::env::var_os(IN_CHILD).is_some() {
        return drops_a_new_server();
    }
    let (_, stderr) = std::io::pipe().unwrap();
    with_stderr("a_closed_stderr_does_not_end_the_launcher", stderr);
}

#[test]
fn a_full_stderr_does_not_stop_the_launcher() {
    if std::env::var_os(IN_CHILD).is_some() {
        return drops_a_new_server();
    }
    let (_reader, stderr) = std::io::pipe().unwrap();
    let flags = |command, flags: i32| {
        // SAFETY: `F_GETFL` and `F_SETFL` read and write one integer; no pointer is passed.
        let flags = unsafe { libc::fcntl(stderr.as_raw_fd(), command, flags) };
        assert_ne!(flags, -1);
        flags
    };
    let blocking = flags(libc::F_GETFL, 0);
    flags(libc::F_SETFL, blocking | libc::O_NONBLOCK);
    while (&stderr).write(&[b'x'; 1 << 12]).is_ok() {}
    while (&stderr).write(b"x").is_ok() {}
    flags(libc::F_SETFL, blocking);
    with_stderr("a_full_stderr_does_not_stop_the_launcher", stderr);
}

// ---- The real server ----

fn parent_of(pid: &Value) -> u32 {
    let out = Command::new("ps")
        .args(["-o", "ppid=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    text.trim().parse().unwrap()
}

#[test]
fn without_a_marker_start_has_no_child() {
    let real = Real::new();
    let log = std::fs::File::create(real.path("stderr")).unwrap();
    let mut command = real.start();
    command.stderr(log);
    let (mut client, pid) = Client::spawn(command);
    client.greet("claude-code");
    let slot = real.slot();
    assert_eq!(slot["pid"], pid, "the process that the client started");
    assert_eq!(slot["ppid"], std::process::id());
    assert!(slot.get("launcher").is_none(), "{slot}");
    client.to = None;
    assert_eq!(client.ended.recv_timeout(PATIENCE), Ok(0));
    let said = std::fs::read_to_string(real.path("stderr")).unwrap();
    assert!(!said.contains("launcher"), "{said}");
}

#[test]
fn with_a_marker_the_server_runs_under_the_launcher_and_its_slot_names_the_client() {
    let real = Real::new();
    // As a client names it: found on the PATH, behind a symlink.
    let installed = real.path("bin/codescout");
    std::os::unix::fs::symlink(BINARY, &installed).unwrap();
    marker::write(&real.marker(), &installed, "a").unwrap();
    let mut paths = real.path("bin").into_os_string();
    paths.push(":");
    paths.push(std::env::var_os("PATH").unwrap());
    let mut command = real.start();
    command.arg0("codescout").env("PATH", paths);

    let (mut client, launcher) = Client::spawn(command);
    client.greet("claude-code");
    let slot = real.slot();
    assert_ne!(slot["pid"], launcher);
    assert_eq!(parent_of(&slot["pid"]), launcher);
    assert_eq!(slot["launcher"], launcher);
    assert_eq!(slot["ppid"], std::process::id());
    let answer = client.call("workspace", json!({"action": "status"}));
    assert!(answer.contains("project"), "{answer}");
    client.to = None;
    assert_eq!(client.ended.recv_timeout(PATIENCE), Ok(0));
    assert!(!is_there(&slot["pid"]));
}

/// A launcher would start that other build in place of the one that the client runs, and an older
/// one does not even know the launcher's options.
#[test]
fn another_build_first_on_the_path_does_not_replace_the_one_that_runs() {
    let real = Real::new();
    real.release("exit 2;", &real.marker(), "other");
    std::fs::rename(real.place.program(), real.path("bin/codescout")).unwrap();
    let mut paths = real.path("bin").into_os_string();
    paths.push(":");
    paths.push(std::env::var_os("PATH").unwrap());
    let mut command = real.start();
    command.arg0("codescout").env("PATH", paths);
    let (mut client, pid) = Client::spawn(command);
    client.greet("claude-code");
    let slot = real.slot();
    assert_eq!(slot["pid"], pid, "the process that the client started");
    client.to = None;
    assert_eq!(client.ended.recv_timeout(PATIENCE), Ok(0));
}

/// Nothing after `--` is read as an option.
#[test]
fn start_with_the_end_of_its_options_runs_under_the_launcher() {
    let real = Real::new();
    real.release("exec", &real.marker(), "a");
    let mut command = real.start();
    command.arg("--").arg0(real.place.program());
    let (mut client, launcher) = Client::spawn(command);
    client.greet("claude-code");
    assert_eq!(real.slot()["launcher"], launcher);
    client.to = None;
    assert_eq!(client.ended.recv_timeout(PATIENCE), Ok(0));
}

/// The server alone ends on these signals although its blocked read of stdin never returns, and
/// records which one came. The launcher must not wait for the client either, nor hide the signal.
#[test]
fn a_stop_signal_ends_the_launcher_with_stdin_open_and_the_server_records_it() {
    for (number, name) in [
        (libc::SIGTERM, "SIGTERM"),
        (libc::SIGHUP, "SIGHUP"),
        (libc::SIGINT, "SIGINT"),
    ] {
        let real = Real::new();
        real.release("exec", &real.marker(), "a");
        let mut command = real.start();
        command.arg0(real.place.program());
        let (mut client, launcher) = Client::spawn(command);
        client.greet("claude-code");
        let server = real.slot();
        assert_eq!(server["launcher"], launcher);
        signal(launcher, number);
        assert_eq!(client.ended.recv_timeout(PATIENCE), Ok(0), "{name}");
        assert!(client.to.is_some());
        assert!(!is_there(&server["pid"]));
        assert_eq!(real.slot()["exit"], name);
    }
}

#[test]
fn sigusr1_makes_the_launcher_take_the_release_at_once() {
    let real = Real::new();
    real.release("exec", &real.marker(), "a");
    let mut command = real.start();
    command.arg0(real.place.program());
    let (mut client, launcher) = Client::spawn(command);
    client.greet("claude-code");
    let first = real.slot()["pid"].clone();
    real.release("exec", &real.marker(), "b");
    signal(launcher, libc::SIGUSR1);
    client.expect_list_changed();
    let slots = real.slots();
    assert_eq!(slots.len(), 2, "{slots:?}");
    assert!(slots.iter().any(|slot| slot["pid"] == first));
    assert!(slots.iter().all(|slot| slot["launcher"] == launcher));
    client.to = None;
    assert_eq!(client.ended.recv_timeout(PATIENCE), Ok(0));
}

#[test]
fn after_a_new_session_id_the_swapped_server_keeps_it() {
    const SESSION: &str = "CLAUDE_CODE_SESSION_ID";
    let real = Real::new();
    // The launcher runs in this process, whose environment is not that of the servers.
    let env: Vec<String> = real
        .env()
        .iter()
        .map(|(name, value)| format!("{name}='{}'", value.display()))
        .collect();
    let release = |session: &str, tag: &str| {
        let run = format!("exec /usr/bin/env -i {} {SESSION}={session}", env.join(" "));
        real.release(&run, &real.place.marker(), tag);
    };
    release("at-the-start", "a");
    let project = real.path("project").into_os_string();
    let mut client = Client::launch_with(Config {
        program: real.place.program(),
        command: vec!["start".into()],
        args: vec!["--project".into(), project],
        client_pid: 4242,
        marker: real.place.marker(),
        slots: real.path("state/codescout/servers"),
        times: Times {
            start_limit: Duration::from_secs(60),
            ..times()
        },
        restarts: 3,
    });
    client.greet("claude-code");
    let mut slot = real.slot();
    assert_eq!(slot["session"], "at-the-start");
    assert_eq!(slot["ppid"], 4242);
    assert_eq!(slot["launcher"], std::process::id());

    // What the companion's SessionStart hook does after `/clear`.
    let old = slot["pid"].clone();
    slot["session"] = "after-clear".into();
    slot["hook_at"] = json!(chrono::Utc::now());
    slot["hook_source"] = "clear".into();
    slot["hook_source_at"] = slot["hook_at"].clone();
    let path = real.path(&format!("state/codescout/servers/{old}.json"));
    let staged = path.with_extension("json.tmp");
    std::fs::write(&staged, slot.to_string()).unwrap();
    std::fs::rename(&staged, &path).unwrap();

    // This build takes the session that the launcher gives it.
    release(&format!("\"${SESSION}\""), "b");
    client.expect_list_changed();
    let slots = real.slots();
    assert_eq!(slots.len(), 2, "{slots:?}");
    let new = slots.iter().find(|slot| slot["pid"] != old).unwrap();
    assert_eq!(new["session"], "after-clear");
    assert_eq!(new["hook_source"], "clear");
    assert_eq!(new["ppid"], 4242);
    assert_eq!(new["launcher"], std::process::id());
    let answer = client.call("workspace", json!({"action": "status"}));
    assert!(answer.contains("project"), "{answer}");
    client.to = None;
    assert_eq!(client.ended.recv_timeout(PATIENCE), Ok(0));
}

/// A release writes over the program that a server runs: that server still knows its own build and
/// names the release that waits, and the server that takes its place says so once.
#[test]
fn a_release_over_the_running_program_is_named_in_status_and_the_swap_is_told_once() {
    let real = Real::new();
    // The binary under a name of its own, which a release may replace: a hard link beside the
    // build, so that nothing copies its hundreds of megabytes.
    let bin = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let program = bin.path().join("codescout");
    std::fs::hard_link(BINARY, &program).unwrap();
    marker::write(&real.marker(), &program, "at-the-start").unwrap();
    let (mut client, launcher) = Client::spawn(real.start_of(&program));
    client.greet("claude-code");
    let first = real.slot()["pid"].clone();
    assert_eq!(real.slot()["launcher"], launcher);
    let background = json!({"command": "echo built", "run_in_background": true});
    let started = client.call("run_command", background);
    let started: Value = serde_json::from_str(&started).unwrap();
    let job = started["output_id"].as_str().unwrap().to_string();

    // A release that cannot start, so the first server stays.
    real.place
        .install_script_as("#!/bin/sh\nexit 1\n", &program);
    marker::write(&real.marker(), &program, "broken").unwrap();
    let status = client.call("workspace", json!({"action": "status"}));
    let status: Value = serde_json::from_str(&status).unwrap();
    assert_eq!(
        status["server"]["release_waiting"]["git_sha"], "broken",
        "{status}"
    );

    // A job that runs holds the change back.
    wait_until("the job ended", || {
        let status = client.call("workspace", json!({"action": "status"}));
        let status: Value = serde_json::from_str(&status).unwrap();
        status["server"]["release_waiting"]["blocked_by"] == json!([])
    });

    // One that starts takes its place.
    let script = format!("#!/bin/sh\nexec '{BINARY}' \"$@\"\n");
    real.place.install_script_as(&script, &program);
    marker::write(&real.marker(), &program, "next").unwrap();
    signal(launcher, libc::SIGUSR1);
    client.expect_list_changed();
    let mut told = Vec::new();
    for _ in 0..2 {
        let id = client.ask("workspace", json!({"action": "status"}));
        let answer = client.answer(id);
        let blocks = answer["result"]["content"].as_array().unwrap();
        told.push(blocks.iter().any(|block| {
            let text = block["text"].as_str().unwrap();
            text.trim_start().starts_with("codescout now runs ")
        }));
    }
    assert_eq!(told, [true, false]);

    // The old server is kept for a while, and its job is over all the same.
    assert!(is_there(&first));
    let gone = client.call("read_file", json!({ "path": job }));
    assert!(gone.contains(" · exit 0 · "), "{gone}");
    assert!(!gone.contains("run the command again"), "{gone}");
    client.to = None;
    assert_eq!(client.ended.recv_timeout(PATIENCE), Ok(0));
}
