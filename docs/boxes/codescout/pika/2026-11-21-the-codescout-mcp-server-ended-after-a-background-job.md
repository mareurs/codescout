---
kind: entry
status: open
title: 'The codescout MCP server ended after a background job finished: every tool, `run_command` included, was gone until `/mcp`, and the job''s exit code was lost'
created: 2026-11-21
entry_kind: friction
status_since: 2026-11-21
---

### U-62 — The codescout MCP server ended after a background job finished: every tool, `run_command` included, was gone until `/mcp`, and the job's exit code was lost

**Valid:** dated 2026-11-21

**When:** 2026-11-21, between 09:43 and 09:50, session `22ef6ed8`. The background job was `./scripts/gate.sh` redirected to a file, about 8 minutes.

**Observed:** the wake text said `The codescout server that ran @bg_00000017 has ended, so @bg_00000017 is no longer valid ... The job (pid 2918654) has also ended; its exit code is unknown.` The next call failed with `No such tool available: mcp__codescout__run_command. Its MCP server 'codescout' has disconnected`. With the server gone only the native `Read`, `Grep` and `Glob` remained, so no command and no commit could run until the operator typed `/mcp`.

**What held:** the whole job output was in a file, and native `Grep` found `GATE EXITS -> FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0` there. The job's own final `echo "gate exit=$?"` was lost.

**Recurrence:** a second disconnect the same day, after a `create_file` call whose file was written (the call's result arrived, the next call found no `codescout` server). `/mcp` fixed it again. Two disconnects in one session, each with all shell access gone, is the cost to weigh.

**Investigated 2026-11-21, cause not found.** Ruled out, each from a read: memory pressure (`earlyoom` logged 65-76 % available and no kill line from 09:30 to 09:55 local, and the journal holds no OOM, core-dump or signal line at the one disconnect I could date to the second); a panic (`.codescout/crash.log` has no entry after 2026-11-19). The only kill sites under `scripts/` are `gate.sh` (children of its own Python process) and `worktree-remove.sh` (holders of a worktree path); that neither hit a server is not shown.

**The one dated disconnect** is a peer session's: its connection closed at 07:42:41Z, 6 s into a `run_command`, with no client SIGINT before it and nothing on the server's stderr. My own client log (`mcp-logs-codescout/2026-11-18T08-18-19-805Z.jsonl`) holds no error or closure line: its last event is 07:35:05Z and the next is my own reconnect at 07:50:34Z. Several sessions' logs show reconnects inside the same few minutes (07:47:15-07:50:55Z and 08:22:41-08:24:12Z). That this was one shared event is NOT shown: each could be an operator's `/mcp`.

**Why nothing more could be read:** `rotate_diagnostic_logs` keeps the 6 newest `diagnostic-*.log` across all servers in `.codescout/`, so a dead server's log is the first to go, and `Rendezvous::gc` removed a dead server's slot with a bare `remove_file`. A clean exit and a crash looked the same. Not changed: the pruning of the diagnostic logs.

**Cost:** one stalled turn.

**Severity:** med.

**Status:** mitigated in `ae5c84086`; the cause is still unknown, but the next occurrence leaves a record.

**What is written now:** `Rendezvous::gc` appends one JSON line to `<state>/codescout/servers/ended.log` for each dead server's slot it removes: `pid`, `session`, `cwd`, `started_at`, `seen_gone_at`, `ppid` and `ppid_alive` (whether the client process that started it was alive when the death was noticed), `exit` and `exit_at`. The stdio server writes the reason it logs as `service_exit` into its own slot on the way out (`SIGTERM`, `SIGHUP`, `SIGINT`, `idle_timeout`, `service:<reason>`, `join_error:<e>`). A line with `"exit":null` and `"ppid_alive":true` means the server vanished while its client lived, by a path it could not see: SIGKILL, a crash or the machine. The file moves to `ended.log.1` past 256 KiB.

**Checked:** unit cases in `src/tools/rendezvous.rs`, and `tests/server_exit_record.rs` with the real binary: SIGTERM leaves `exit=SIGTERM`, a closed stdin leaves `service:Closed`, SIGKILL leaves none and the next start logs it. Live probe: a binary without the change leaves no `exit` field, the new one does.

**Live, 2026-11-21 13:3x:** two `ended.log` lines from two `/mcp` reconnects. The first is my previous server (an old binary, so `exit` null, `ppid_alive` true). The second is the first server with the change: `exit` `SIGINT`, `ppid_alive` true, and the client's own log has `Sending SIGINT to MCP server process` at the same second, with the in-flight call failing `Connection closed`. That restart was the client's, not a crash.

**Not shown:** whether the original unexplained disconnects recur, and what `ended.log` will say when they do. A line with `"exit":null` and `"ppid_alive":true` and no matching `Sending SIGINT` in the client log would be one.

### Now

2026-12-21, one more dated disconnect mid-`run_command`, from a consumer repository (promoted from its frictions box, filed there 2026-12-16): 2026-12-15 about 17:50 local, one call ran `git worktree add -b <branch> ../<sibling> dev && cd ../<sibling> && scripts/<link-script> ...`. The answer was `Connection closed`, and the codescout server was listed as disconnected, then reconnected. Afterwards the branch existed at the right commit, but the directory did not and `git worktree list` had no entry: the command died between creating the branch and checking it out. `git worktree add ../<sibling> <branch>` (no `-b`) repaired it; a retry of the same line would have failed on the existing branch. No reproduction. `<state>/codescout/servers/ended.log` on that machine starts on 2026-12-19, so it no longer holds the line for this exit. Lesson for agents: after a `Connection closed` on a multi-step command, read the state (branch, worktree, files) before a retry.
