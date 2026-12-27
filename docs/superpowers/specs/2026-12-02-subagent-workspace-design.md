# A subagent has a workspace of its own

Status: merged 2026-12-02: `experiments` `eef170f04`, `claude-plugins` `main` `05c24c3e`; checked 2026-12-03 in a live
interactive session. A session open before the merge needs `/reload-plugins` and `/mcp`. Not pushed. Idea: `knowledge/horizon`
`2026-12-01-a-subagent-has-a-workspace-of-its-own-and-its-activate-does`.

## Intent

A subagent can `workspace(action="activate")` another project or worktree. The main agent's
active project does not change. After that, the subagent passes relative or absolute paths and no
`workspace=`.

## What was measured (2026-12-02, Claude Code 2.1.334, auto mode)

- The server gets no agent identity today. `principal-stamp.mjs` rewrites nothing in auto mode,
  and `usage.db` holds `agent_id` on no row from 2026-11-18 to 2026-12-02.
- A `PreToolUse` hook that only reads gets `agent_id` and `tool_use_id`. Headless run, one parent
  call and one `general-purpose` subagent call: the subagent payload held `agent_id`, the parent
  payload did not, and both `tool_use_id` values equal the server's `usage.db.tool_use_id`.
- All 521 `claude-code` rows of 2026-12-02 hold a `tool_use_id`.
- Relative paths already work: `create_file` with a relative `path` and a `workspace=` pin wrote
  under the pin, and `validate_write_path` joins a relative path to the project root.

## Other harnesses (measured 2026-12-02)

A probe MCP server logged `initialize` and each `tools/call` while a parent and one subagent called
it.

- **Codex 0.172.0.** The subagent's call reached a second server process (its own `initialize`).
  `_meta.sessionId` is shared; the subagent's `_meta.threadId` differs from it and
  `x-codex-turn-metadata` holds `thread_source: "subagent"` and `parent_thread_id`. One run. A
  subagent's `activate` therefore cannot move its parent. Not measured: whether the subagent's
  process starts on the parent's activated project; it likely does not.
- **OpenCode 2.4.2** (local model). Parent and subagent share one server process.
  `_meta."ai.opencode/sessionID"` differs: the subagent has its own session id. The call carries no
  parent id. The server does not read this key today.

So the identity source differs per harness: the side record (Claude Code), nothing needed for
isolation (Codex), the `_meta` session id (OpenCode). OpenCode needs the parent link too, or a
subagent that never activates follows the server default and not its parent's activation.
Open: how the server learns it. Proposed: the companion's OpenCode plugin knows `parentID` and
writes it in the same side record.

## Design

1. **Identity channel.** For a subagent's codescout call, the companion hook writes one record,
   `tool_use_id → <session_id>/<agent_id>`, in the rendezvous directory the companion and the
   server already share. It rewrites no input. The server reads the record with the
   `_meta` tool use id, then deletes it. This replaces the argument stamp in Claude Code. Codex
   keeps the argument stamp.
2. **Default root per principal.** The server keeps `principal → root` in memory until it exits.
3. **One selection site.** At dispatch, a call with no `workspace=` from a principal that has a
   root gets that root. An explicit `workspace=` wins.
4. **`activate` by a subagent** sets only its own root. Every activation is read-write, as today.
   The response says whom it moved: this subagent, or every caller.
5. **No `activate`, no change.** A subagent that never activates follows the main agent's project,
   including a later change of it, as today.
   *Replaced 2026-12-27 (`115752ee8`):* the server stores the root that its first call resolves to, so
   a later change by the main agent no longer moves it.
6. **Paths.** A relative path resolves against the caller's root; an absolute path stays as is.
   Both are accepted on every tool that takes a path, and in `run_command`'s `cwd`.
7. **Surfaces** that say "pass `workspace=` on each call, never `activate`" change in the same
   work: `.codescout/system-prompt.md`, the `workspace-state` guide,
   `docs/architecture/companion-plugin.md`, the companion's `subagent-guidance.mjs`.

## Approaches

- **A, chosen by the operator:** identity by a side record, then a default root per principal.
- **B:** one server process per subagent. Full isolation, no server change. It likely needs a
  named agent type and changes tool names (neither verified).
- **C:** keep `workspace=` on each call. No cost; one forgotten pin writes to the main checkout.

## Limits

- No companion, or a client without a tool use id: today's behaviour.
- If the hook fails, a subagent's unpinned call resolves to the main agent's project. The
  `activate` response (point 4) shows this at activation; a later failure stays silent.
- A fork starts with no root of its own. Its first call gives it the main agent's project of that
  moment (since `115752ee8`).

## The plan must verify

- Every tool path honours the dispatch root. Some code reads the active project directly
  (`agent/mod.rs`, `server.rs`, `librarian/mod.rs`, `tools/config`, `tools/memory`,
  `read_file`, `semantic_search`, `path_security`); these are not audited.
- `activate` by workspace project id (sub-project focus) works per principal.
- The companion hooks that join a relative path to the session's cwd
  (`core/edit-guards.mjs`, `dirtyCheckContext`) and the worktree write guard see the caller's root.
- A record the server does not consume (a denied call) does not pile up.
- Per-call state that is not the project: `@cmd_*` buffers, `approve_write` roots, the status
  block. Default: they stay shared.

## Done when

A headless auto-mode run shows: a subagent activates a second repository, writes a relative path
there with no `workspace=`, and a parent write made after that lands in the parent's project.

## Checked end to end (2026-12-02, Claude Code 2.1.334, auto mode)

`claude -p --model sonnet --permission-mode auto --mcp-config <codescout built from this branch>
--strict-mcp-config`, with `CLAUDE_CODE_PLUGIN_DIRS` on the companion worktree and a temporary
`XDG_STATE_HOME`, in a fresh repository `A` beside `B`. One subagent: `activate path=../B`, then
`create_file` with a relative path and no `workspace=`, then a native `Bash` write, then a native
`Bash` with `run_in_background`. Then the parent wrote with `create_file` and `Bash`.

Result: `B` holds only the subagent's two files, `A` only the parent's two. The background `Bash`
was denied and wrote nothing. The `activate` answered `moved: this subagent`. No record file stayed
behind. The brief names `../B`: an absolute foreign path made the companion rewrite the `Agent`
call, which auto mode refuses.

## Limit found by the review

The roots lived only in the server's memory. After a restart a subagent's unpinned call resolved to
the main agent's project, while the companion still held the old root, so its worktree guard allowed
the write.

Closed 2026-12-03: the server saves each root as `agent_roots/<session>.<agent>` under its state
directory and reads it after a restart. Records live for a week. A saved root whose directory is
gone is still restored, so the call fails and does not land in the default project. The companion is
unchanged.
