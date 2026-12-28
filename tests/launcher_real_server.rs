//! The launcher with the real server: a thousand requests across three new releases, the guides
//! of a session across one, and the project of a session after its server was killed.

#![cfg(unix)]

mod launcher_support;

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use codescout::launcher::marker;
use launcher_support::{is_there, list_changed, signal, tool_call, Client, Real, BINARY, PATIENCE};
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

// ---- After a server was killed ----

impl Run {
    /// Another project of the session, with a note that names it.
    fn project(&self, name: &str) -> PathBuf {
        let root = self.real.path(name);
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("note.txt"), format!("the note of {name}")).unwrap();
        root.canonicalize().unwrap()
    }

    /// The project that every server of the session starts in.
    fn start_project(&self) -> PathBuf {
        self.real.path("project").canonicalize().unwrap()
    }

    /// The slot of the server that serves now: the last one that started and still runs.
    fn slot(&self) -> Value {
        let mut slots = self.real.slots();
        slots.retain(|slot| is_there(&slot["pid"]));
        slots.sort_by_key(|slot| slot["started_at"].as_str().unwrap().to_string());
        slots.pop().unwrap()
    }

    /// Kills the server that serves now, as the system does when memory is short, and waits until
    /// another one took over.
    fn crash(&mut self) {
        let pid = self.slot()["pid"].as_u64().unwrap();
        signal(pid as u32, libc::SIGKILL);
        self.wait_for_swap();
    }

    /// Sends these calls in one write and gives the text blocks of each answer. The first activation
    /// in a server also sends `list_changed`.
    fn at_once(&mut self, calls: &[(&str, Value)]) -> Vec<Vec<String>> {
        let mut bytes = String::new();
        let first = self.client.id + 1;
        for (tool, args) in calls {
            self.client.id += 1;
            bytes += &format!("{}\n", tool_call(self.client.id, tool, args.clone()));
        }
        self.client.send_bytes(bytes.as_bytes());
        let mut answers = vec![Vec::new(); calls.len()];
        let mut open = calls.len();
        while open > 0 {
            let message = self.client.next();
            if message == list_changed() {
                continue;
            }
            let at = message["id"].as_u64().unwrap() - first;
            answers[at as usize] = texts(&message);
            open -= 1;
        }
        answers
    }

    fn call(&mut self, tool: &str, args: Value) -> Vec<String> {
        self.at_once(&[(tool, args)]).remove(0)
    }

    fn activate(&mut self, root: &Path) {
        let answer = self.call("workspace", json!({"action": "activate", "path": root}));
        assert!(!answer[0].contains("\"error\""), "{answer:?}");
    }

    /// Two writes at once are refused and leave no file in `roots`. The refusal holds these
    /// `parts`.
    fn expect_refusals(&mut self, parts: &[String], roots: &[&Path]) {
        let write = |name: &str| ("create_file", json!({"path": name, "content": "x"}));
        let answers = self.at_once(&[write("one.txt"), write("two.txt")]);
        for answer in &answers {
            let body: Value = serde_json::from_str(&answer[0]).unwrap();
            let text = format!("{} {}", body["error"], body["hint"]).replace("\\\"", "\"");
            for part in parts {
                assert!(text.contains(part), "no {part:?} in {text}");
            }
        }
        for root in roots {
            for name in ["one.txt", "two.txt"] {
                assert!(!root.join(name).exists(), "{name} in {}", root.display());
            }
        }
    }

    fn end(mut self) {
        self.client.to = None;
        assert_eq!(self.client.ended.recv_timeout(PATIENCE), Ok(0));
    }
}

/// How many blocks are the line that a server adds to its first result after another one died.
fn told_of_the_end(answers: &[String]) -> usize {
    let line = |text: &&String| {
        text.trim_start()
            .starts_with("codescout ended unexpectedly at ")
    };
    answers.iter().filter(line).count()
}

/// What a refusal says when the project was `was` and is `now`.
fn names(was: &Path, now: &Path) -> Vec<String> {
    let (was, now) = (was.display(), now.display());
    vec![
        "codescout ended unexpectedly at ".to_string(),
        format!("The active project was {was} and is {now} now, so this call was not run."),
        format!("Call workspace(action=\"activate\", path=\"{was}\") to go on there"),
        format!("path=\"{now}\" to stay"),
    ]
}

#[test]
fn after_a_crash_in_another_project_no_call_runs_until_one_is_chosen() {
    let mut run = Run::new();
    let (start, other) = (run.start_project(), run.project("other"));
    assert_eq!(run.slot().get("moved"), None);
    run.activate(&other);
    assert_eq!(run.slot()["moved"], json!({"to": other}));

    run.crash();
    let parts = names(&other, &start);
    run.expect_refusals(&parts, &[&start, &other]);
    // A server that dies before the agent chose hands the question on.
    run.crash();
    run.expect_refusals(&parts, &[&start, &other]);

    run.activate(&other);
    run.call("create_file", json!({"path": "one.txt", "content": "x"}));
    assert!(other.join("one.txt").exists() && !start.join("one.txt").exists());
    run.activate(&start);
    assert_eq!(run.slot().get("moved"), None);
    run.end();
}

#[test]
fn an_old_server_that_takes_over_again_runs_no_call_until_a_project_is_chosen() {
    const AGENT: &str = "launcher-real-server/agent-a";
    let mut run = Run::new();
    let (start, other, third) = (
        run.start_project(),
        run.project("other"),
        run.project("third"),
    );
    let as_agent = |mut args: Value| {
        args["dev.codescout.mcp/agentId"] = AGENT.into();
        args
    };
    let choose = |root: &Path| as_agent(json!({"action": "activate", "path": root}));
    let note = as_agent(json!({"path": "note.txt"}));
    run.call("workspace", choose(&other));
    let first = run.slot()["pid"].clone();
    run.release();
    run.wait_for_swap();
    assert_ne!(run.slot()["pid"], first);
    // The first server holds the root from before the swap in memory.
    run.call("workspace", choose(&third));
    run.activate(&other);

    run.crash();
    assert_eq!(run.slot()["pid"], first);
    run.expect_refusals(&names(&other, &start), &[&start, &other]);
    let read = run.call("read_file", note.clone());
    assert!(read[0].contains("the note of third"), "{read:?}");
    // A root of its own is no choice for the others.
    run.call("workspace", choose(&other));
    run.expect_refusals(&names(&other, &start), &[&start, &other]);

    run.activate(&start);
    run.call("create_file", json!({"path": "one.txt", "content": "x"}));
    assert!(start.join("one.txt").exists());
    run.end();
}

#[test]
fn after_a_crash_in_the_first_project_the_calls_run_and_the_line_says_what_happened() {
    let mut run = Run::new();
    run.crash();
    let read = ("read_file", json!({"path": "note.txt"}));
    let answers = run.at_once(&[read.clone(), read.clone()]);
    assert!(answers.iter().all(|answer| answer[0].contains(NOTE)));
    assert_eq!(told_of_the_end(&answers.concat()), 1, "{answers:?}");
    assert!(!told(&answers.concat()), "{answers:?}");
    let later = run.call(read.0, read.1.clone());
    assert_eq!(told_of_the_end(&later), 0, "{later:?}");

    // The old server says it too when it takes over again.
    run.release();
    run.wait_for_swap();
    run.crash();
    let answers = run.at_once(&[read.clone(), read]);
    assert!(answers.iter().all(|answer| answer[0].contains(NOTE)));
    let answers = answers.concat();
    assert_eq!(told_of_the_end(&answers), 1, "{answers:?}");
    let back = "the server from before the swap serves again";
    assert!(answers.iter().any(|text| text.contains(back)));
    run.end();
}

#[test]
fn after_a_crash_without_a_slot_no_call_runs_until_a_project_is_chosen() {
    let mut run = Run::new();
    let start = run.start_project();
    let pid = run.slot()["pid"].as_u64().unwrap();
    let slot = format!("state/codescout/servers/{pid}.json");
    std::fs::remove_file(run.real.path(&slot)).unwrap();
    signal(pid as u32, libc::SIGKILL);
    run.wait_for_swap();
    let now = start.display();
    let parts = [
        format!("can have been another one and is {now} now, so this call was not run."),
        format!("Call workspace(action=\"activate\", path=\"{now}\") to stay"),
    ];
    run.expect_refusals(&parts, &[&start]);
    run.activate(&start);
    run.call("create_file", json!({"path": "one.txt", "content": "x"}));
    assert!(start.join("one.txt").exists());
    run.end();
}

/// Exercises all four recovery gaps end-to-end through the real server under the launcher:
/// 1. Bare-id activate while lost is refused (cannot open start workspace's same-named member).
/// 2. Activating the lost member's full path restores its parent workspace and workspace memories.
/// 3. A subagent without a root is refused with a `workspace=` hint, and pinning succeeds.
/// 4. `resources/read` is refused while the default project is lost.
#[test]
fn after_a_crash_in_a_workspace_member_recovery_gates_bare_id_subagent_and_resources() {
    let mut run = Run::new();
    let start = run.start_project();
    // Give the start project a member named `api` too, so bare-id activation would collide.
    let start_api = start.join("api");
    std::fs::create_dir_all(start_api.join("src")).unwrap();
    std::fs::write(
        start.join("Cargo.toml"),
        "[package]\nname = \"project\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::write(
        start_api.join("Cargo.toml"),
        "[package]\nname = \"api\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::write(start_api.join("note.txt"), "start-api").unwrap();

    // Another workspace `other` with its own member `api` and a workspace-scoped memory.
    let other = run.project("other");
    let other_api = other.join("api");
    std::fs::create_dir_all(other_api.join("src")).unwrap();
    std::fs::write(
        other.join("Cargo.toml"),
        "[package]\nname = \"other\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::write(
        other_api.join("Cargo.toml"),
        "[package]\nname = \"api\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::write(other_api.join("note.txt"), "other-api").unwrap();
    let ws_mem_dir = other.join(".codescout/projects/api/memories");
    std::fs::create_dir_all(&ws_mem_dir).unwrap();
    std::fs::write(ws_mem_dir.join("arch.md"), "member-memory-body").unwrap();

    // Activate `other`, then focus member `api`: slot records both `moved` and `moved_workspace`.
    run.activate(&other);
    let focus = run.call("workspace", json!({"action": "activate", "path": "api"}));
    assert!(!focus[0].contains("\"error\""), "{focus:?}");
    let slot = run.slot();
    assert_eq!(slot["moved"], json!({"to": other_api}));
    assert_eq!(slot["moved_workspace"], json!(other));

    run.crash();

    // Gap 4: `resources/read` (project-dependent) and `resources/list` are refused while default
    // is lost, while static `doc://` guides remain readable.
    run.client.id += 1;
    let res_id = run.client.id;
    run.client.send(&json!({
        "jsonrpc": "2.0",
        "id": res_id,
        "method": "resources/read",
        "params": {"uri": "project://summary"},
    }));
    let res_reply = run.client.answer(res_id);
    assert_eq!(res_reply["error"]["code"], -32000, "{res_reply}");
    let res_msg = res_reply["error"]["message"].as_str().unwrap();
    assert!(
        res_msg.contains(&other_api.display().to_string()),
        "{res_msg}"
    );

    run.client.id += 1;
    let list_id = run.client.id;
    run.client.send(&json!({
        "jsonrpc": "2.0",
        "id": list_id,
        "method": "resources/list",
    }));
    let list_reply = run.client.answer(list_id);
    assert_eq!(list_reply["error"]["code"], -32000, "{list_reply}");

    run.client.id += 1;
    let doc_id = run.client.id;
    run.client.send(&json!({
        "jsonrpc": "2.0",
        "id": doc_id,
        "method": "resources/read",
        "params": {"uri": "doc://progressive-disclosure"},
    }));
    let doc_reply = run.client.answer(doc_id);
    assert!(doc_reply.get("error").is_none(), "{doc_reply}");

    // Gap 1: bare-id ("api") and relative ("./api") activates are refused and do not open start's `api`.
    for non_abs in ["api", "./api"] {
        let bare = run.call("workspace", json!({"action": "activate", "path": non_abs}));
        let bare_body: Value = serde_json::from_str(&bare[0]).unwrap();
        assert!(
            bare_body["error"]
                .as_str()
                .unwrap()
                .contains(&format!("activating \"{non_abs}\" was refused")),
            "{non_abs}: {bare_body}"
        );
        assert!(
            bare_body["hint"]
                .as_str()
                .unwrap()
                .contains(&other_api.display().to_string()),
            "{non_abs}: {bare_body}"
        );
    }

    // Gap 3 + Missing test #2: subagent without a root gets a `workspace=` hint, not activate.
    let subagent = "launcher-real-server/sub-no-root";
    for _ in 0..2 {
        let sub_refusal = run.call(
            "read_file",
            json!({"path": "note.txt", "dev.codescout.mcp/agentId": subagent}),
        );
        let body: Value = serde_json::from_str(&sub_refusal[0]).unwrap();
        let hint = body["hint"].as_str().unwrap();
        assert!(hint.contains("workspace="), "{body}");
        assert!(!hint.contains("action=\"activate\""), "{body}");
    }
    let pinned = run.call(
        "read_file",
        json!({
            "path": "note.txt",
            "workspace": other_api,
            "dev.codescout.mcp/agentId": subagent,
        }),
    );
    assert!(pinned[0].contains("other-api"), "{pinned:?}");

    // Gap 2: following the refusal hint with `other/api`'s full path restores workspace `other`
    // focused on member `api`, keeping workspace memories intact and lifting all refusals.
    run.activate(&other_api);
    let mem = run.call("memory", json!({"action": "read", "name": "arch"}));
    assert!(mem[0].contains("member-memory-body"), "{mem:?}");
    let wrote = run.call(
        "memory",
        json!({"action": "write", "name": "after", "content": "written-after-restore"}),
    );
    assert!(!wrote[0].contains("\"error\""), "{wrote:?}");
    assert!(
        ws_mem_dir.join("after.md").exists(),
        "memory write after restore must go to parent workspace member memory dir"
    );
    assert!(
        !other_api.join(".codescout/memories/after.md").exists(),
        "memory write after restore must not go to standalone member memory dir"
    );
    let restored_slot = run.slot();
    assert_eq!(restored_slot["moved"], json!({"to": other_api}));
    assert_eq!(restored_slot["moved_workspace"], json!(other));

    // `resources/read` succeeds again once restored.
    run.client.id += 1;
    let res_ok_id = run.client.id;
    run.client.send(&json!({
        "jsonrpc": "2.0",
        "id": res_ok_id,
        "method": "resources/read",
        "params": {"uri": "project://summary"},
    }));
    let res_ok = run.client.answer(res_ok_id);
    assert!(res_ok.get("error").is_none(), "{res_ok}");
    assert!(res_ok["result"]["contents"].is_array(), "{res_ok}");

    run.end();
}
