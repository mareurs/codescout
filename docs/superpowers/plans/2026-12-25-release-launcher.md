# Release Launcher Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Claude Code session takes a new codescout release by itself after `scripts/rb.sh`, with no `/mcp` and at no moment without a working server.

**Architecture:** `codescout start` becomes a small single-threaded launcher that holds the client's pipes and runs the real server as its child. When a release marker names a new build, it starts the new child beside the old one, changes over between two requests, and can go back. The server gains one private method, `codescout/swapReady`, and the texts that tell the agent.

**Tech Stack:** Rust, `libc` (`poll`, a self-pipe for signals), `serde_json`, `sha2`, all already in `Cargo.toml`. No new dependency, no tokio in the launcher.

**Spec:** `docs/superpowers/specs/2026-12-25-server-swaps-itself-design.md` (approach B). Read both.

## Global Constraints

- Work in `.worktrees/release-launcher`, branch `feat/release-launcher`. Commit your own paths only (`git add -- <p>`, `git commit -- <p>`). No push, no merge, no `rb.sh`, no `cargo rb`, no write to `~/.cargo/bin`, `target/release` of the main checkout, or `~/.local/state/codescout`: live sessions use them.
- Targeted tests only: `scripts/with-slot.sh cargo test <filter>`. Not the full gate. Tests put state in a temp folder, never in the real state folder.
- Never signal a process that the test did not start.
- Unix only: `#[cfg(unix)]` around the launcher. On Windows, and with `--transport http`, `start` stays as it is.
- No marker on the machine: `start` behaves as today, with no second process.
- Values: marker look every 30 s; quiet 120 s; start of a new child at most 60 s; old child kept 60 s; the same build retried once after 10 min; a dead child restarted at most 3 times in 10 min; a `take` request lapses after 10 min.
- A request is never sent to a second child.
- Tests change no environment variable of their own process (`tests/env_mutation_isolation.rs`).
- Comments and docs say what holds now, not the history. English only. The repository is public: name no private project or person.

## Review Focus

1. The child writes a large answer while the launcher writes a large request to it: nobody may block for ever. (Task 3)
2. The client cancels a request: the server never answers it, so it must not count as in flight, and the launcher must never answer it: Claude Code closes the connection on an answer to a cancelled request. (Task 2)
3. The old child still writes after the change (progress, a late notification): nothing of it reaches the client. (Task 2)
4. The client's id is a string, or equal to an id the launcher uses: answers go to the right side. (Task 2)
5. The server was meant to end (`SIGTERM`, the idle window, exit 0): the launcher ends too and does not start it again. (Task 3)

## Files

| File | Holds |
|---|---|
| `src/launcher/mod.rs` | `run_if_needed`, the config, the public names |
| `src/launcher/marker.rs` | the release marker: write, read, hash, the path |
| `src/launcher/router.rs` | the MCP side as a pure state machine: no I/O, no clock |
| `src/launcher/pump.rs` | processes, `poll`, signals, timers; drives the router |
| `src/server/swap.rs` | `swapReady`, its conditions, the swap notice |
| `tests/launcher.rs`, `tests/fixtures/launcher/fake_server.py` | the process tests |
| `tests/launcher_real_server.rs` | the stress with the real binary |

---

### Task 1: The release marker

**Files:** Create `src/launcher/mod.rs`, `src/launcher/marker.rs`. Modify `src/lib.rs`, the `Commands` enum of `src/main.rs`.

**Interfaces — Produces:**
```rust
pub struct Marker { pub sha256: String, pub git_sha: String, pub at: String /* RFC 3339 */ }
pub fn default_path() -> Option<PathBuf>;                 // <per_user_state_dir>/codescout/release.json
pub fn read(path: &Path) -> Option<Marker>;               // None: absent, unreadable or not JSON
pub fn write(path: &Path, binary: &Path, git_sha: &str) -> anyhow::Result<Marker>; // atomic, mode 0600
pub fn sha256_of(path: &Path) -> std::io::Result<String>; // streamed
```
CLI: `codescout release mark [--git-sha <sha>]` marks the binary that runs the command (its own `current_exe`), prints `marked <git sha> as the installed release`, and refuses with exit 1 when that file is not the one that `codescout` on the `PATH` resolves to, naming both paths.

- [ ] **Step 1: Failing tests** in `marker.rs`: `write_then_read_gives_the_same_marker`; `a_marker_that_is_half_written_reads_as_none`; `the_marker_is_private` (mode `0o600`); `the_hash_changes_with_one_byte`. And in `tests/launcher.rs`: `release_mark_refuses_a_binary_that_is_not_the_installed_one` (child process with its own `PATH` and `XDG_STATE_HOME`: exit 1, no marker file).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test launcher`. Expected: does not compile, or fails.
- [ ] **Step 3: Implement.** The default `--git-sha` is the sha that the binary was built from (what `current_writer().git_sha` gives).
- [ ] **Step 4: Run again.** Expected: pass.
- [ ] **Step 5: Commit** `feat(launcher): a marker names the installed release`.

### Task 2: The router

**Files:** Create `src/launcher/router.rs`.

**Interfaces — Produces:**
```rust
pub enum To { Client, Current, Next }
pub struct Out { pub to: To, pub line: Vec<u8> }          // line without '\n'
pub enum Ready { Yes { session: Option<String> }, No { why: String } }
pub struct Router { /* private */ }
impl Router {
    pub fn new() -> Self;
    pub fn from_client(&mut self, line: Vec<u8>) -> Vec<Out>;
    pub fn from_current(&mut self, line: Vec<u8>) -> Vec<Out>;
    pub fn from_next(&mut self, line: Vec<u8>) -> Vec<Out>;
    pub fn in_flight(&self) -> usize;                     // both directions, own requests not counted
    pub fn tool_calls_seen(&self) -> u64;
    pub fn client_name(&self) -> Option<&str>;            // from the saved `initialize`
    pub fn initialized(&self) -> bool;
    pub fn ask_ready(&mut self) -> Vec<Out>;              // codescout/swapReady to Current
    pub fn take_ready(&mut self) -> Option<Ready>;        // its answer, once
    pub fn greet_next(&mut self) -> Vec<Out>;             // initialize to Next; `initialized` and tools/list follow its answer
    pub fn next_is_proven(&self) -> bool;                 // tools/list came back with one tool or more
    pub fn change_over(&mut self) -> Vec<Out>;            // Next becomes Current; list_changed to Client
    pub fn forget_next(&mut self);
    pub fn current_died(&mut self) -> Vec<Out>;           // one JSON-RPC error per unanswered client request
}
```
Rules: the launcher's own request ids are strings `codescout-launcher-<n>`, and an answer is the launcher's only when it comes from the child that was asked. Client lines go out byte for byte as they came. A line that is not JSON goes to `Current` unchanged (the server answers it). `notifications/cancelled` with a `requestId` in flight removes that id, and the launcher answers it never. The error of `current_died` has code `-32000` and the message `codescout ended during this call and was started again; the call may have taken effect, check before you repeat it`. An error answer to `swapReady` is `Ready::No { why: "this server does not know swapReady" }`.

- [ ] **Step 1: Failing tests**, one per rule, on literal JSON lines: `a_request_is_in_flight_until_its_answer`; `a_string_id_and_a_number_id_are_two_requests` (`1` and `"1"`); `a_cancelled_request_is_not_in_flight_and_gets_no_error_when_the_child_dies`; `a_request_of_the_server_is_in_flight_until_the_client_answers`; `a_client_id_equal_to_a_launcher_id_still_reaches_the_client`; `the_greeting_replays_the_client_s_own_initialize_and_hides_the_answers`; `an_empty_tool_list_is_not_proven`; `after_the_change_over_lines_go_to_the_new_child_and_the_client_reads_list_changed_once`; `a_child_that_dies_gives_one_error_per_open_request`; `lines_pass_byte_for_byte` (odd spacing and key order kept); `a_line_that_is_not_json_goes_to_the_server`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test launcher::router`. Expected: fail.
- [ ] **Step 3: Implement.** Ids are kept as `serde_json::Value`. A JSON-RPC batch array: count each member.
- [ ] **Step 4: Run again.** Expected: pass.
- [ ] **Step 5: Commit** `feat(launcher): the router keeps ids, greets a new server and changes over`.

### Task 3: The process loop

**Files:** Create `src/launcher/pump.rs`, `tests/fixtures/launcher/fake_server.py`. Modify `tests/launcher.rs`.

**Interfaces — Consumes:** Tasks 1 and 2. **Produces:**
```rust
pub struct Config {
    pub program: PathBuf,            // started for each child; symlinks not resolved
    pub args: Vec<OsString>,         // the arguments of `start`, unchanged
    pub client_pid: u32,
    pub marker: PathBuf,
    pub times: Times,                // look, quiet, start_limit, keep_old, retry, restart_window, take_lapse
    pub restarts: u32,               // 3
}
impl Default for Times { /* the values of Global Constraints */ }
/// Runs until the client closes, a stop signal comes, or the server ends on its own with code 0. Gives the exit code.
pub fn run(cfg: Config, client_in: OwnedFd, client_out: OwnedFd, wake: OwnedFd) -> i32;
```
`wake` carries one byte per signal: `T` stop, `U` take now. Each child is started as `program args... --launched-by <client_pid>`, a child that takes over also with `--swapped-at <unix seconds>`, and with `CLAUDE_CODE_SESSION_ID` set to the session id of `Ready::Yes` when there is one. Its stderr is inherited.

The steps of a swap are those of section 4 of the spec. The hash of `program` is taken before the start and again when the new child is proven; both must equal the marker's. A client whose name is not `claude-code` gets no swap. `take` skips the quiet time and nothing else.

All descriptors that the loop writes are non-blocking, with a queue for each; the loop reads from all sources while a queue is not empty. A stop or the end of `client_in`: close the stdin of every child, pass a signal on as `SIGTERM`, wait at most 25 s, then `SIGKILL` a child that is left.

`fake_server.py` answers `initialize`, `tools/list`, `tools/call` (`echo`, `pid`, `sleep`, `big` with n bytes, `die`) and `codescout/swapReady`; a line `BEHAVIOUR = "..."` at its top, which the test replaces, makes it `ok`, `exit_at_start`, `hang`, `no_tools`, `busy` or `die_after_5_calls`. It appends each request it reads to a log file that the test names.

- [ ] **Step 1: Failing tests** in `tests/launcher.rs`, with pipes, a temp copy of the fixture as `program`, and short times:
  - `a_release_is_taken_between_two_requests`: the `pid` answer changes; the client reads one `list_changed`; no error.
  - `with_no_new_release_the_child_stays`; `a_binary_that_the_marker_does_not_name_is_not_taken`.
  - `requests_across_three_swaps_get_one_answer_each`: 1,000, 4 at a time; the logs of all children together hold each id once.
  - `a_big_request_and_a_big_answer_at_once_do_not_block`: 4 MiB each way, done within 20 s.
  - `a_new_server_that_{exits,hangs,has_no_tools}_is_dropped`: three tests; the old pid answers on, the client reads no `list_changed`; one retry after `retry`, then no more.
  - `a_binary_replaced_during_the_start_is_dropped`.
  - `a_new_server_that_dies_soon_gives_the_session_back_to_the_old_one`.
  - `a_server_that_dies_later_is_started_again_and_the_open_call_gets_an_error`; `the_fourth_death_in_the_window_ends_the_launcher`.
  - `a_busy_server_delays_the_swap`; `a_call_in_flight_delays_the_swap`; `another_client_is_not_swapped`; `take_skips_the_quiet_time`.
  - `a_server_that_ends_with_code_0_ends_the_launcher`; `the_client_closing_ends_every_child`; `a_stop_signal_ends_every_child`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --test launcher`. Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run the file 5 times.** Expected: pass each time; no child left (`pgrep -f fake_server.py` empty).
- [ ] **Step 5: Commit** `feat(launcher): run the server as a child and change over to a new release`.

### Task 4: The server knows its launcher

**Files:** Create `src/server/swap.rs`. Modify `src/main.rs` (`main`, `Commands::Start`), `src/launcher/mod.rs`, `src/platform/mod.rs`, `src/tools/rendezvous.rs`, `src/server.rs` (`on_custom_request`), and `src/agent/{auto_reindex,build_check}.rs` for the questions they must answer.

**Interfaces — Produces:**
```rust
// launcher/mod.rs — called first in main(), before the runtime; None: go on as the server
pub fn run_if_needed(args: &[OsString]) -> Option<i32>;
// platform/mod.rs — parent_pid() gives this value once it is set
pub fn set_client_pid(pid: u32);
// server/swap.rs
pub struct Launched { pub client_pid: u32, pub swapped_at: Option<i64> }
pub async fn blockers(server: &CodeScoutServer) -> Vec<String>;   // empty: ready
```
`start` gets the hidden options `--launched-by <pid>` and `--swapped-at <unix seconds>`. `run_if_needed` runs the launcher only for `start` over stdio, without `--launched-by`, when the marker file exists; it finds `program` from `argv[0]` and `PATH`, installs the handlers of `SIGTERM`, `SIGHUP`, `SIGINT` (`T`) and `SIGUSR1` (`U`) on a self-pipe, and calls `pump::run`.

`codescout/swapReady` answers `{"ready": true, "session": "<current id>"}` or `{"ready": false, "why": "<blockers, joined by '; '>"}`. The session is the rendezvous's current one, so after `/clear` the new one. The slot gets the field `launcher`: the pid of the launcher (the real parent), absent without one. Blockers, with these texts: `a background job is running`; `an index build is running` (project, or a library in `FetchingSources` or `Indexing`); `a build check is running or pending`; `a reindex is pending`; `the active project is not the one the server started with`.

- [ ] **Step 1: Failing tests.** In `swap.rs`: one per blocker (only that one set: exactly its text), `an_idle_server_is_ready`, `a_root_of_a_subagent_does_not_block`. In `rendezvous.rs`: `the_slot_names_the_client_as_parent_and_the_launcher`. In `tests/launcher.rs`, with the real binary (`CARGO_BIN_EXE_codescout`) and temp state: `without_a_marker_start_has_no_child`; `with_a_marker_the_server_runs_under_the_launcher_and_its_slot_names_the_client`; `after_a_new_session_id_the_swapped_server_keeps_it` (stamp the slot with another session as the hook does, swap, read the new slot).
- [ ] **Step 2: Run** the filters `swap`, `rendezvous`, `launcher`. Expected: fail.
- [ ] **Step 3: Implement.** Check each user of `platform::parent_pid()` with `references`: all must mean the client.
- [ ] **Step 4: Run again**, and `cargo test --test server_exit_record`. Expected: pass.
- [ ] **Step 5: Commit** `feat(server): start under the launcher and say when a swap may come`.

### Task 5: What the agent reads

**Files:** Modify `src/server/swap.rs`, `src/server.rs` (`call_tool_inner`), `src/tools/output_buffer.rs`, `src/tools/config/mod.rs` (`status`).

**Interfaces — Consumes:** `Launched`, `blockers`, `marker::read`.

- The first tool result of a child with `--swapped-at` has this block at its end, once: `codescout now runs <git sha, 9 characters> (since <HH:MM local>, no /mcp needed); handles (@cmd_, @tool_, @bg_, @file_, @ack_) and write approvals from before are gone.`
- `@bg_` ids are made like the other handles (`now` plus the counter), so no id of an earlier server comes back.
- In a swapped child, an unknown handle's error starts with `from before the swap to a new codescout at <HH:MM>; run the command again` in place of its present guess at a near handle.
- `workspace(action="status")`: `server.release_waiting: {"git_sha": …, "blocked_by": […]}` when the marker names another build than the running one; else absent.

- [ ] **Step 1: Failing tests:** `the_first_result_after_a_swap_names_the_build_once`; `a_server_that_was_not_swapped_says_nothing`; `bg_ids_do_not_restart_from_one`; `an_old_handle_after_a_swap_says_run_it_again`; `status_names_a_waiting_release_and_what_blocks_it`; `status_is_silent_when_the_running_build_is_the_marked_one`.
- [ ] **Step 2: Run.** Expected: fail.
- [ ] **Step 3: Implement.** Follow the present way of adding a once-only block in `call_tool_inner`. Update tests and prompt texts that name `@bg_00000001`.
- [ ] **Step 4: Run** the new tests and `cargo test output_buffer`. Expected: pass.
- [ ] **Step 5: Commit** `feat(server): tell the agent that the build under it changed`.

### Task 6: The release scripts

**Files:** Modify `src/launcher/mod.rs` and `src/main.rs` (`release take`), `scripts/rb.sh`, `scripts/stale-servers.sh`, `scripts/peer-sessions.sh`, `scripts/worktree-remove.sh`, `tests/rb-guard.sh`, `tests/stale-servers.sh`, `tests/peer-sessions.sh`, `tests/worktree-remove.sh`, `docs/RELEASE.md`, `CLAUDE.md` (the release line, inside its byte budget), the memory `development-commands` and the law `mcp-binary-symlink` in `docs/boxes`.

- `codescout release take [--session <id>]` (default: `CLAUDE_CODE_SESSION_ID`) reads the slots, sends `SIGUSR1` to the live `launcher` pid of that session after it checked that this process runs a `codescout … start`, and prints `this session takes the release after this call`. No launcher: exit 1, `this session has no launcher: type /mcp once`.
- `rb.sh`: after a green build, when the built file is the installed one, `release mark`, then `release take` if a session id is set. Else it prints how to mark after the copy. `rb.sh --mark` only marks. A failure of either is one warning line; the exit code stays that of the build. Seam for the suite: `CODESCOUT_RB_RELEASE_CMD`.
- The three scripts: a process with `--launched-by` is a server; its real parent is a `launcher`. A launcher on a deleted binary is listed as `launcher, no action`. A stale server under a launcher is listed as `takes the release by itself`, not under "type /mcp".

- [ ] **Step 1: Failing rows** in the four shell suites, one per rule above, with both the row that acts and the one that does not; Rust: `take_signals_only_a_codescout_launcher_of_that_session` (a slot that names a pid of another program: no signal, exit 1).
- [ ] **Step 2: Run** the four suites and the test. Expected: the new rows fail.
- [ ] **Step 3: Implement**, then change the docs: `/mcp` is needed only in a session without a launcher and for other clients.
- [ ] **Step 4: Run again**, and `scripts/with-slot.sh cargo test --test audit_doc_refs`. Expected: pass.
- [ ] **Step 5: Commit** `feat(release): rb.sh marks the release and the session takes it`.

### Task 7: The real server under load, and by hand

**Files:** Create `tests/launcher_real_server.rs`.

- [ ] **Step 1: Test** `the_real_server_answers_a_thousand_requests_across_three_swaps`: two copies of `CARGO_BIN_EXE_codescout` that differ in one appended byte, put in turn at `program`, each marked; temp state and project; every fifth request a `workspace(action="status")`. Each id is answered once, no error, three `list_changed`, three different server pids, and the first result after each swap holds the notice.
- [ ] **Step 2: Test** `guides_are_not_sent_again_after_a_swap`: the same session id; a guide that the first server delivered does not come a second time.
- [ ] **Step 3: Run** the file 3 times. Expected: pass. Record the launcher's `RssAnon` and `VmRSS` after the load in the report.
- [ ] **Step 4: By hand** (the coordinator, not a subagent): an interactive Claude Code session on a private binary path and state folder; a swap between two calls; then two sessions at once. Write the result in the spec, under "Shown for B".
- [ ] **Step 5: Commit** `test(launcher): the real server across three swaps`.

## After the last task

An Opus review of the whole branch against the spec, with a mutation look at the tests of Tasks 2 and 3. Then the operator decides about merge and release: until `rb.sh` runs with this code, nothing changes for a live session.
