# The stdio server swaps itself to a new release: design

Status: proposed 2026-12-25. Approach A is chosen; this document waits for the operator's approval. Size: medium, `src/server.rs` and `scripts/rb.sh`.

## Intent

After a release build, each open Claude Code session keeps the old server until a person types `/mcp` in it, and an agent that waits for the new code stops until then. In 14 days one operator typed about 55 messages that say only "reconnected". The server should take the new release by itself.

**Goals:** no `/mcp` after `scripts/rb.sh`; the session never ends up without a server; an agent is told when the code under it changed.

**Not goals:** surviving a crash of the server; plugin reloads; LSP muxes (they end by themselves); Windows; clients other than Claude Code, until the probe is repeated on them.

**It fails if** a session loses its server, a request is lost, or a call runs in another project than the agent thinks. Each is worse than a `/mcp`.

## What was shown

The probe `srv.py`, attached to [[2026-12-25-the-stdio-server-replaces-itself-with-a-new-release-in-the]], ran `execv` on itself between two calls. The pid, the parent and the pipes stayed. Claude Code 2.1.358 read the tool list again after `notifications/tools/list_changed` and called a tool that only the new image had, with `-p` and in an interactive session. Not shown yet: the same with codescout; whether new server `instructions` reach a running session (assume they do not).

## Approaches

| | For | Against |
|---|---|---|
| **A. `execv` in place (chosen)** | no extra process; pid and parent pid stay, and the hooks match sessions by them; every terminal | a bad release can spread; Unix only |
| B. A launcher keeps the pipes and restarts a child | survives a crash too | one more process per session; the parent pid no longer names the client; a second program that must itself never change |
| C. A terminal tool types `/mcp` | no change here | only in terminals that the tool owns; may type into the operator's text |

## Design

### 1. The release marker says what may be taken

`scripts/rb.sh`, after a build that exits 0, writes `<state>/codescout/release.json`: the path, size, mtime and inode of the installed binary, its git sha, and the time. A plain `cargo build` or `cargo rb` writes none.

A server looks at the marker every 30 s. It has work when the marker is newer than its own start and the binary at **its own** start path matches the marker's identity. The marker only says yes: the server never runs a path that it read from the marker. No marker, no swap, so a machine that does not use `rb.sh` sees no change.

### 2. The moment

All of these must hold:

- no request is in flight, and no server request waits for the client's answer;
- no background job of this server runs, and no index build does;
- the active project is the one that the server started with, for the main agent and for each subagent;
- no tool call for 120 s. For the server whose session ran `rb.sh`, 0 s: the script finds it among its parent processes and names its pid in the marker.

A condition that does not hold only delays the swap. A `/mcp` typed by hand still works.

### 3. No byte is lost

`guard_stdio` already passes each line between the client and rmcp, so it counts the requests that wait for a reply. Its input changes on Unix: `tokio::io::stdin()` keeps a blocking `read` open on another thread, and a request that arrives during the swap would be read by the old image and lost. In its place, one thread waits in `poll` on stdin and on a wake pipe, and reads only when stdin is ready. To swap, the server wakes it; it stops before the next read and answers whether it holds a part of a line. If it does, the swap waits. What the client writes from then on stays in the pipe for the new image.

### 4. The new release proves itself first

Before the swap the server starts the new binary as a child, with its own arguments, in a temporary state folder, and sends `initialize` and `tools/list`. It goes on only if both answers come within 20 s and the list is not empty. Otherwise the old image stays and writes the reason beside the marker, and no server tries that release again.

### 5. One session first

The first server that is ready takes the file `<marker>.first` (created exclusively) and swaps. When its new image has answered one request from the client and lived for 60 s, it writes `<marker>.proven`. The others wait for that file. If the first server's process is gone before it wrote the file, the release is marked bad and nobody else takes it.

### 6. The swap

The old image saves the client's `initialize` line, shuts down its LSP clients as on exit, waits for the writer to finish, and calls `execv` with the same arguments and environment plus one variable that names the saved line's file (private, mode 0600). If `execv` returns, the old image starts its reader again and stays.

The new image gives the saved line to rmcp through `guard_stdio` and drops the reply, because the client already has one. So rmcp and every handler start as they do today, with the client's name and capabilities. It then deletes the file and the variable, and sends `notifications/tools/list_changed`.

### 7. What the agent reads

- The first tool result after a swap has one line: `codescout now runs <sha> (swapped at 14:05, no /mcp needed); @cmd_* and @tool_* handles from before are gone.`
- An unknown handle after a swap says the same and to run the command again.
- `workspace(action="status")` names a release that waits and what delays it.
- `rb.sh`, `stale-servers.sh`, `docs/RELEASE.md` and the memory `development-commands` stop asking for `/mcp`, except for a server that started before this change, a client other than Claude Code, and a release marked bad.

## Tests

Test first, against a real child process on real pipes:

1. Two builds of a small fixture server around `guard_stdio`: 1,000 requests sent without pause across a swap; each gets one answer, none gets two.
2. A request written between the reader's stop and `execv` is answered by the new image.
3. For each condition of section 2, a case where only that condition fails, and no swap follows.
4. A new binary that exits, hangs, or gives an empty list: the old image goes on answering.
5. The first server dies before `.proven`: no other server swaps.
6. After a swap the session keeps its slot, its guide ledger (no guide is delivered twice) and its client name.
7. By hand, once: codescout itself in an interactive Claude Code session, then two sessions at the same time.

## Consequences

- A release reaches every idle session within minutes, also one that no gate passed: `rb.sh` warns about that today and does not refuse. Sections 4 and 5 catch a release that does not start or dies early. They do not catch a wrong answer.
- Sessions that run now need one last `/mcp`.
- One session can hold two builds. This is already so with `/mcp`; `usage.db` records the build of each call.
- `server.rs` gets a second way to start, which each later change of the start code must keep working. Test 6 guards it.

## Calls made here, open to correction

- 120 s of quiet. Shorter reaches the sessions sooner and loses more `@cmd_*` handles in the middle of work.
- An ungated release is taken too. The other choice, only a gated one, would keep `/mcp` for each quick build.
- Claude Code only, by the client name in `initialize`.

## Left to the builder

File layout, the names of the files beside the marker, and whether the fixture server is a test binary or an example.
