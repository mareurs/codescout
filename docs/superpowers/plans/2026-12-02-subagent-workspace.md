# Subagent Workspace Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or
> superpowers:executing-plans, task by task.

**Goal:** a subagent's `workspace(action="activate")` moves only that subagent, in Claude Code and
OpenCode.

**Architecture:** the server learns who calls from a per-harness source, keeps a root per
principal, and fills `ToolContext::workspace_override` at dispatch when the call carries no pin.
Everything downstream already honours that field.

**Spec:** `docs/superpowers/specs/2026-12-02-subagent-workspace-design.md`

## Global Constraints

- No identity → today's behaviour, byte for byte. Codex is out of scope (bug
  `2026-12-02-codex-a-subagent-gets-its-own-codescout-server-process-and`).
- An explicit `workspace=` wins over a principal root.
- A subagent's `activate` calls neither `Agent::activate` nor `activate_within_workspace`, nor
  `note_activation`, and does not re-arm the path banner or the status block of the server.
- Relative and absolute paths are both accepted; a relative one resolves against the caller's root.
- Record directories, under `per_user_state_dir()/codescout/`:
  `agent_calls/<tool_use_id>` (text: `<session_id>/<agent_id>`, consumed on read) and
  `agent_links/<session_id>` (text: the parent session id, kept). A key that is not
  `[A-Za-z0-9_-]{1,128}` is ignored. A record file over 512 bytes is ignored. Files older than
  24 h are removed at server start.
- Repository text is English. Stage by explicit path; commit by pathspec.
- Work in a worktree per repository; every codescout call there carries `workspace=`.

## Review Focus

- A subagent root whose directory was deleted: the call is refused and names the root; it never
  falls back to the default.
- A record for another call (stale or foreign key): ignored, never adopted.
- The main agent re-activates after a subagent activated: the subagent keeps its own root, although
  `Agent::activate` clears the resident workspaces.
- A pinned call from a subagent with a root: the pin wins and the root is unchanged.
- An OpenCode link cycle (`a → b → a`): lookup stops, default applies.

---

### Task 1: Prove the mod gives the same identity as a command hook

**Files:** none kept (throwaway probe in the scratch directory).

- [ ] Run a headless `claude -p --permission-mode auto` with a mod that logs each codescout
  `tool.call` envelope's `tool_use_id` and `agentId`, one parent call and one subagent call, in a
  fresh temporary git project.
- [ ] Pass: the subagent envelope has `agentId`, the parent has none, and both `tool_use_id` values
  equal `.codescout/usage.db.tool_use_id` of that project.
- [ ] Fail: stop and report. Tasks 2–4 stand; Task 5 needs another writer.

### Task 2: The server reads who calls

**Files:** Create `src/tools/agent_records.rs`; modify `src/tools/mod.rs`, `src/server.rs`
(`from_parts_with_env`, `dispatch_tool_call`), `src/tools/session_key.rs`.

**Interfaces — produces:**

```rust
pub struct AgentRecords { /* dir: Option<PathBuf> */ }
impl AgentRecords {
    pub fn new(state_codescout_dir: Option<PathBuf>) -> Self;      // also removes files > 24 h
    pub fn take_call(&self, tool_use_id: &str) -> Option<String>;  // agent_calls, consumed
    pub fn parent_of(&self, session_id: &str) -> Option<String>;   // agent_links, kept
}
// session_key.rs
pub const OPENCODE_SESSION_META_KEY: &str = "ai.opencode/sessionID";
pub fn opencode_session_from_meta(meta: Option<&serde_json::Map<String, Value>>) -> Option<String>;
```

In `dispatch_tool_call`, right after `principal_from_arguments`:
`asserted_principal = stamp.or_else(|| tool_use_id.and_then(take_call))`. The rest of dispatch
(ledger, usage `agent_id`, guide re-arm) then works unchanged for a Claude Code subagent.

- [ ] Failing tests in `agent_records.rs`: `take_call_returns_the_record_once`,
  `take_call_ignores_a_key_with_a_path_separator`, `an_oversized_record_is_ignored`,
  `new_removes_records_older_than_a_day`.
- [ ] Failing dispatch test: `a_call_record_names_the_agent_in_the_usage_row` (send
  `_meta."claudecode/toolUseId"`, write the record, assert `usage.db.agent_id`).
- [ ] Implement; the directory comes from the same injected environment `GuideRearmInbox` uses.
- [ ] `cargo test agent_records` and the dispatch test pass; commit
  `feat(server): learn the calling agent from a call record`.

### Task 3: A root per principal, applied at dispatch

**Files:** Create `src/agent/principal_roots.rs`; modify `src/agent/mod.rs`, `src/server.rs`;
test `src/server/principal_root_tests.rs`.

**Interfaces — consumes** Task 2. **Produces:**

```rust
impl Agent {
    pub async fn set_principal_root(&self, principal: &str, root: PathBuf);
    pub async fn principal_root(&self, principal: &str) -> Option<PathBuf>;
}
/// The key a root is stored and looked up under, and whether the caller is a subagent.
struct Caller { key: String, is_subagent: bool }
```

- Claude Code: subagent iff the principal holds an agent id; key = principal.
- OpenCode: key = session id from `_meta`; subagent iff `parent_of(key)` is `Some`. Lookup walks
  the links (at most 8 steps, no repeats) until a stored root is found.
- The map lives beside the registry, not inside it, so `Agent::activate` does not clear it.
- In `dispatch_tool_call`, after `extract_workspace_override`: with no pin, use the caller's root.
  It then goes through `ensure_resident` and `refuse_pin` like a pin; the refusal text says it is
  the subagent's activated root.

- [ ] Failing tests: `an_unpinned_call_resolves_to_the_callers_root`,
  `an_explicit_pin_wins_over_the_callers_root`, `the_parent_keeps_the_default`,
  `a_root_survives_the_parents_activate`, `a_deleted_root_is_refused_not_replaced`,
  `an_opencode_child_inherits_its_parents_root`, `an_opencode_link_cycle_falls_back_to_the_default`,
  `a_relative_write_lands_under_the_callers_root`.
- [ ] Implement; tests pass; `cargo test --lib server::` stays green.
- [ ] Commit `feat(server): a root per agent, filled in at dispatch`.

### Task 4: `activate` by a subagent, and every path tool

**Files:** Modify `src/tools/config/mod.rs` (`ActivateProject::call`,
`build_activation_response`), `src/server.rs` (the `is_activate` re-arm); test
`src/server/principal_root_tests.rs`.

- A subagent caller: resolve `path` (relative → against the caller's current root), check it is a
  directory, `ensure_resident`, `set_principal_root`, and build the response for that root.
- The response carries `"moved": "this subagent"`; a main-agent activation carries
  `"moved": "every caller"`.
- A subagent that names a workspace project id, or a member of the current workspace, is refused:
  `sub-project focus is per server; pass project_id= or workspace= on the calls`.

- [ ] Failing tests: `a_subagent_activate_leaves_the_default_root_alone`,
  `a_subagent_activate_response_says_whom_it_moved`,
  `a_subagent_activate_of_a_workspace_member_is_refused`,
  `a_subagent_activate_does_not_rearm_the_status_block`.
- [ ] Failing table test `every_path_tool_honours_the_callers_root`: for `read_file`,
  `create_file`, `edit_file`, `edit_code`, `symbols`, `grep`, `tree`, `run_command` (`cwd`),
  `memory`, `search_by_description`, `workspace status`: two projects with distinct marker content,
  a subagent rooted at the second, assert the second's marker (or, for a write, the file's place).
  A tool that reads the default instead is a defect to fix in this task.
- [ ] Implement; tests pass; commit `feat(workspace): a subagent's activate moves only itself`.

### Task 5: Companion writers (repository `claude-plugins`)

**Files:** Modify `codescout-companion/hooks/register.ts`, `core/edit-guards.mjs`,
`subagent-guidance.mjs`, `harnesses/opencode/plugins/codescout-companion.js`; tests beside each.

- Claude Code mod: for a codescout tool call with `agentId` and `tool_use_id`, write
  `agent_calls/<tool_use_id>` before the call. No input rewrite.
- OpenCode plugin: on `execute.before` for a codescout tool in a session with a `parentID`, write
  `agent_links/<sessionID>`.
- Remove `principalStampInput` from the Claude Code path; Codex keeps it.
- `subagent-guidance.mjs`: say `activate` is safe for a subagent; keep the `workspace=` advice for
  harnesses without identity.
- Worktree write guard and `dirtyCheckContext` join a relative path to the session's cwd. After a
  subagent's activate, the guard must not deny, and the warning must name the right file: record
  the activated root per agent in the PostToolUse activate path and read it there.

- [ ] Tests: record written for a subagent call, none for a parent call, none for a non-codescout
  tool, input unchanged; OpenCode link written only for a child; guard allows a write after the
  agent's own activate.
- [ ] Run the repository's hook tests; commit `feat(companion): tell codescout which agent calls`.

### Task 6: Surfaces and the end-to-end check

**Files:** Modify `.codescout/system-prompt.md`, `src/prompts/guides/workspace-state.md`,
`docs/architecture/companion-plugin.md`; update the design's status; move the horizon idea on.

- [ ] Say: a subagent may `activate`; it moves only itself (Claude Code, OpenCode); in Codex pass
  `workspace=`.
- [ ] `./scripts/gate.sh` green.
- [ ] Headless `claude -p`, auto mode, with the built binary and the companion: a subagent
  activates a second repository, writes a relative path with no `workspace=`; the parent then
  writes. Pass: each file is in its own repository. Record the command and result in the design.

## Limits kept

A nested Claude Code subagent follows the main default, not its parent subagent's root. A server
restart drops the roots. A failed record write makes that call resolve to the default.
