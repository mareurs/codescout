# The stdio server takes a new release without /mcp: design

Status: implemented, merged and installed 2026-12-26 (`d36ec7fd5`); extended to Antigravity (`antigravity-client`) and Codex (`codex-mcp-client`) 2026-12-27. Approved 2026-12-25, second version, approach B. The first version chose approach A (`execv` in place). A review against the code found that A can leave a session with no server, so this version proposes approach B. Size: medium.

## Intent

After a release build, each open Claude Code session keeps the old server until a person types `/mcp` in it, and an agent that waits for the new code stops until then. In 14 days one operator typed about 55 messages that say only "reconnected". The session should take the new release by itself.

**Goals:** no `/mcp` after `scripts/rb.sh`; at no moment a session without a working server; an agent is told when the code under it changed.

**Not goals:** plugin reloads; LSP muxes (they end by themselves); Windows; a swap for clients other than Claude Code, Antigravity and Codex, until it is tried on them.

**It fails if** a session loses its server, a request is lost or answered twice, or a call runs in another project than the agent thinks. Each is worse than a `/mcp`.

## Approaches

| | For | Against |
|---|---|---|
| A. The server calls `execv` on itself | no extra process | the old image is gone before the new one has served anything: if it dies, an interactive session has no server. Needs its own stdin reader so that no byte is lost, a trial child, and a first-session protocol |
| **B. A launcher holds the pipes; the server is its child (proposed)** | the new server answers before the old one stops, and the old one can take over again; no byte is lost, because one process reads stdin; the server's transport code does not change | one more small process per session; the launcher itself stays at its version until the session restarts |
| C. A terminal tool types `/mcp` | no change here | only in terminals that the tool owns; may type into the operator's text |

**Shown for B, with the installed codescout and a throwaway launcher (`launch.py`, `stress.py`, attached to [[2026-12-25-the-stdio-server-replaces-itself-with-a-new-release-in-the]]):**

- 1,000 requests, 4 at a time, across 3 swaps: 1,000 answers, none twice, no error. The new child answered `initialize` after about 0.1 s.
- `claude -p` 2.1.358 went on after a swap that fell between its start and its first tool call.
- Claude Code reads the tool list again after `notifications/tools/list_changed`, also in an interactive session (shown with the probe of approach A).

**Shown for B, with the launcher and the server of this design** (`tests/launcher_real_server.rs`, debug build, the client is the test, each release is taken on `SIGUSR1`):

- 1,000 requests, 4 at a time, every fifth a `workspace(action="status")`, across 3 swaps: 1,000 answers, none twice, no error, three `list_changed`, four servers. The first result of each new server held the line of section 5 and the next one did not.
- In three runs the 1,000 requests took 14.6 to 15.3 s, and each swap came 0.57 to 0.61 s after its release. Each fell between two batches, with nothing open; a request that arrives at the change is covered with the fake server (`tests/launcher.rs`).
- After the load the launcher held 10 MB of memory of its own (`RssAnon`); its `VmRSS`, which counts the pages of the program too, was 45 to 57 MB.
- A guide of the session that was delivered before a swap was not sent again.

**Shown for B by hand, in interactive Claude Code 2.1.358 sessions** (debug build, private program path and state folder, 2026-12-26):

- One session, with `codescout release take`: the new server was up 1 s later and answered the next call, with the line of section 5. The call after that did not have the line.
- The same session, a second release with no `take`: it changed by itself after the 120 s of quiet, and the next call had the line. No second call was made there.
- Two sessions at once, with no `take`: each changed by itself, under its own launcher, and its next call had the line. No second call was made there either.
- The old server was gone at the next look, 77 s after the change (one change looked at), and no process was left after the sessions ended. Each launcher held 1 to 7 MB of its own memory and had one thread.

**Shown for B by hand, with live Codex and Antigravity clients** (throwaway launcher-swap probe, 2026-12-27):

- **`codex-mcp-client` (`codex-cli 0.180.0`):** sends `server/discover` before `initialize` (`clientInfo = {"name": "codex-mcp-client", "title": "Codex", "version": "0.180.0"}`, numeric ids `0, 1, 2, ...`). Survives child swap + `notifications/tools/list_changed` cleanly: call 1 ran on child v1, swap ran between calls, call 2 ran on child v2 with zero errors or drops. Nuance: Codex `0.180.0` does not re-fetch `tools/list` on `notifications/tools/list_changed`, so existing tools immediately run on the new binary while newly added tools appear on the next session start.
- **`antigravity-client` (`agy`, `v1.0.0`):** sends `server/discover` before `initialize` (`clientInfo = {"name": "antigravity-client", "version": "v1.0.0"}`, numeric ids `1, 2, 3, ...`). Survives child swap + `notifications/tools/list_changed` cleanly AND immediately re-fetches `tools/list`, calling both existing tools on child v2 and a newly added v2-only tool in the same turn. Verified live on this host (2026-12-27): `/usr/bin/agy --conversation ...` is both `slot.ppid` of the launched `codescout` server and the direct parent of `agy`'s native `run_command` shell (`bash -> agy`).

**Not shown:** whether new server `instructions` reach a running session (assume not); the memory of a release build; macOS.

## Design

### 1. The launcher

`codescout start` over stdio on Unix, when a release marker (section 2) exists on the machine, runs as the launcher and starts the server as its child: the program that the client named, the same arguments, and `--launched-by <client pid>`, which says it is the child. With no marker it is today's server, so nothing changes for a user who does not build with `rb.sh`. When the client names `codescout` without a path and the `PATH` gives another file than the one that runs, there is no launcher.

The launcher is started before the tokio runtime is built. It is single-threaded, uses `poll`, and knows of MCP only: lines, request ids, `initialize`, `initialized`. It saves the last two. It must stay small, because a session keeps its launcher for life.

The child takes the client's pid from that argument and gives it as `platform::parent_pid()`. So the slot file, the session registry and the companion hooks go on matching by the client's pid.

When stdin ends or a stop signal comes, the launcher passes it on, waits for the child, and exits with the child's code. A child that does not end within 25 s of the stop is killed. If the launcher is killed, the child's stdin ends and it exits as today.

### 2. The release marker says what may be taken

`rb.sh`, after a build that exits 0, writes `<state>/codescout/release.json`: the SHA-256 and git sha of the binary, and the time. It does so only when the built file **is** the installed one (the target of the `codescout` on the `PATH`). A build in another worktree is marked after the copy, with `rb.sh --mark`. A plain `cargo build` or `cargo rb` writes none.

The launcher looks at the marker every 30 s. It has work when the binary at its own start path has the marker's hash and the running child is another build. It never runs a path that it read from the marker.

### 3. The moment

The launcher sees that no request is in flight in either direction and that no tool call came for 120 s. Then it asks the child over the same pipe, with the private method `codescout/swapReady`. The child says no, with a reason, while:

- a background job, an index build (project or library), a build check or a pending reindex is running;
- the result of a build check did not reach the agent yet;
- the default project is not the one that the server started with. Roots of subagents do not count: they are on disk and are restored.

If yes, the answer holds the current session id, which after `/clear` is not the one in the environment. A no delays the swap to the next look.

**The session that builds** does not wait 120 s: `rb.sh` ends with `codescout release take`, which finds the launcher by the session id in the slot files under Claude Code (or `--session`), or by the nearest ancestor process owning a running launcher under Antigravity (`ANTIGRAVITY_AGENT=1`) and Codex (`CODEX_THREAD_ID` / `CODEX_SESSION_ID`), and signals it. A direct launcher ancestor (`run_command` inside MCP) matches 1:1. A client-parent ancestor (`slot.ppid`) signals when a unique session match or a single live launcher exists under that parent (if a shared parent hosts only one live launcher, that launcher is signalled); when several launchers share one parent process without a unique session match (e.g. multiple Codex app-server threads), `release take` signals none and lets the 120 s quiet timer swap each session. Inside a PID-namespaced sandbox or separate daemon where no ancestor matches, the launched server likewise takes the marked release once its 120 s quiet timer elapses. Otherwise the swap comes at the first moment that meets the other conditions, so after the call or the job that ran `rb.sh`.

### 4. The swap

1. The launcher starts the new child, exporting the current session id as `CLAUDE_CODE_SESSION_ID` only when the client is `claude-code`. It compares the SHA-256 of the program file with the marker before the start. When the child has listed its tools, it compares the file with the hash from before the start. It does not read `/proc/<pid>/exe`.
2. It sends the saved `initialize` and `initialized` and a `tools/list`, and keeps the answers for itself. The old child serves the client all this time.
3. When the list is there and not empty, and no request is in flight, it asks `swapReady` once more, sends every later line to the new child, and sends the client `notifications/tools/list_changed`.
4. The old child stays for 60 s with its stdin open. Then its stdin is closed and the launcher waits for it.

If step 2 does not end in 60 s, or the new child exits, the new child is stopped and the old one goes on. The launcher tries the same build once more after 10 min, then not again in this session.

**After a death.** If the new child dies within the 60 s of step 4, the old child takes over again. If the current child dies while a new one starts, the new one takes over. Else the launcher starts the installed binary again, at most 3 times in 10 min. The client gets `list_changed`. A request that was in flight in a dead child gets an error that says that it may have run in part. It is never sent a second time, because it may have written.

The server that takes over starts in, or never left, the project of the session's start, and the dead one may have been in another. So that no call runs in a project that the agent does not think of:

1. A server keeps `moved` in its slot while its default project is not the one that it started with: `{"to": "<path>"}`. It is on disk before the call that changed the project is answered.
2. The launcher reads the slot of the dead child before it collects the process, so no other server has removed it: the session id, which the next child is started with, and `moved`. With no slot, or one that it cannot read, `moved` is `"not_known"`.
3. It tells the server that takes over with one private request, `codescout/tookOver`, with `died_at` (Unix seconds), `served_before` (it is the old child) and `moved`. The lines of the client wait until the answer is there.
4. While `moved` is given, that server refuses each tool call that would run in its default project, `workspace` excepted, until one is activated. A call with `workspace=` and a subagent with a root of its own run. Its own slot says the same `moved` until then, so a second death loses nothing. It counts as a reason against a swap.
5. An old child reads the roots of the subagents from disk again.

A server that answers the request with an error, or not within the 60 s of a start, serves all the same. When `moved` is given, the launcher then answers each tool call that it held with the refusal; the later ones run.

### 5. What the agent reads

- The first tool result after a swap has one line: `codescout now runs <sha> (since 14:05, no /mcp needed); handles (@cmd_, @tool_, @bg_, @file_, @ack_) and write approvals from before are gone.`
- After a death it is another line: `codescout ended unexpectedly at 16:16 and was started again, now <sha>; handles (…) and write approvals of the ended server are gone.` An old child says `and the server from before the swap serves again` there.
- A call that is refused because the project is lost says: `codescout ended unexpectedly at 16:16 and was started again. The active project was /b and is /a now, so this call was not run. Call workspace(action="activate", path="/b") to go on there, or path="/a" to stay, then repeat the call.`
- A handle's id is made from the clock, so an old handle is not the name of new output, and the hint tells it by the time in its id: `from before the swap to a new codescout at 14:05; run the command again.` For `@file_` it says `read the file again`. A `@bg_` job that still runs, or that ended, is named with its log and, where it was recorded, its exit code, and gets no advice to run the command again.
- Write approvals are not carried over: the next write outside the project asks again. This is what `/mcp` does today.
- `workspace(action="status")` names a release that waits (`server.release_waiting`) and what holds it back at this moment (`blocked_by`), not the last no that the launcher got. An empty `blocked_by` does not name the 120 s of quiet, nor a release that the launcher gave up on or that is not installed. A status call is a tool call, so it starts the quiet time again.
- `rb.sh`, `stale-servers.sh`, `docs/RELEASE.md` and the memory `development-commands` stop asking for `/mcp`, except in a session that has no launcher, and for other clients.
- `stale-servers.sh`, `peer-sessions.sh` and `worktree-remove.sh` learn the launcher as a third kind. One that runs a deleted binary needs no action.

## Tests

Test first, with real processes on real pipes:

1. The stress of the probe as a test: 1,000 requests across 3 swaps, one answer each.
2. For each condition of section 3, a case where only that one fails, and no swap follows.
3. A new binary that exits at once, hangs, gives an empty list, or is replaced during the start: the old child goes on, and the client sees nothing.
4. The new child dies 5 s after the swap: the old one answers the next request. A child dies in the middle of a call: an error for that call, and the next one works.
5. After `/clear` and a swap: the new session id in the slot, guides neither held back nor given twice, the client's name and pid as before.
6. A handle from before the swap is refused with the text of section 5.
7. By hand, once: an interactive Claude Code session, then two at the same time.

## Consequences

- A release reaches every quiet session within minutes, also a release that no gate passed: `rb.sh` warns about that today and does not refuse. A release that does not start or dies early is held back. A release that gives wrong answers is not.
- A release that raises the schema of a shared database locks out the servers of the old build, as today, and here also the old child that waits in step 4. Taking the release everywhere shortens that time.
- The launcher's side of `swapReady`, of `tookOver`, of the arguments it adds and of `CLAUDE_CODE_SESSION_ID`, and the `session` and `moved` of a slot, which it reads, are a contract between versions: a later release may add to it and not change it.
- If a client kills the launcher with SIGKILL, a server that hangs can outlive both: nobody is left to kill it after the 25 s.
- Sessions that run now need one last `/mcp`.

## Calls made here, open to correction

- 120 s of quiet. Shorter reaches the sessions sooner and loses more handles in the middle of work.
- An ungated release is taken too. Taking only a gated one would keep `/mcp` for each quick build.
- Only when `initialize` names Claude Code (`claude-code`), Antigravity (`antigravity-client`), or Codex (`codex-mcp-client`).

## Left to the builder

File layout, the names of the variables, and the fixture binaries of the tests.
