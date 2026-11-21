---
kind: entry
status: open
title: The doc tool leaves the MCP surface and ledger work goes through codescout py
created: 2026-11-18
entry_kind: direction
log:
- '2026-11-18 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
source: conversation with the operator, 2026-11-18, session 65d9443f
status_since: 2026-11-18
when: next
---

**Claim (operator, 2026-11-18):** the whole `doc` tool leaves the MCP tool list. An agent does ledger work through `codescout py`, `codescout call doc` and the verbs of a box. The runtime box ([[2026-11-18-the-root-box-is-the-runtime-box-with-verbs-from-the-binary]]) and the box indexes replace the schema as the place where an agent learns the work.

**Rests on:** [[2026-11-18-what-each-doc-action-costs-in-the-mcp-tool-surface-per]]

**What it frees:** `doc` is 19601 of the 57444 characters of the tool surface, about one third (that experiment, measured at `43b818729`). The question [[2026-11-18-how-much-tool-surface-headroom-must-project-2-free-and-which]] stops at 13 of the 18 actions; this direction is the whole tool.

**What must hold first.** Each line says how it was checked on 2026-11-18.

1. **The door records usage.** It records nothing today: [[2026-11-18-a-doc-call-through-the-door-leaves-no-row-in-usage-db]]. Without it, the removal cannot be measured, and neither can its failures.
2. **The guide reaches the agent at the moment of the call.** The MCP server adds a guide section to the first call that needs it (`_guide_hint`; the emitter is in `src/server.rs` and `src/tools/core/guide_emit.rs`, found by grep). The door answers I saw carried none. The box spec measured what the moment is worth: closings without an anchor were 17% when the session saw the rule and 42% when it did not.
3. **One store on both paths.** On the branch `integration/identity-e4-e8-20261117` the CLI context reads the old catalog (`DerivedSource::Absent`, `src/cli/mod.rs:85`) and the MCP server reads the derived index. Identity plan E4c closes that. Until then a script and a tool call can see different rows.
4. **A markdown body passes a shell safely.** A body with a backtick or a quote breaks an inline argument. The session that filed this entry wrote a helper of 25 lines to turn a markdown draft into the JSON that a verb reads. Stdin and a quoted heredoc are the safe forms.
5. **The common work has a short form.** Root sessions that called each action in 14 days: `get` 44 of 52, `find` 42, `update` 42, `create` 39 (the correction in the experiment; the first text counted ids and said 100 of 132, 81, 71 and 49). That is 75% to 85% of the root sessions that use `doc`, so these four change the habit of most of them and need a verb or a one-line form before the tool goes.
6. **A write through the door has an author.** `scripts/file-provenance.py` resolves the file of a `doc` write only for the MCP tool names (`mcp__codescout__doc` and two legacy names, in `scripts/write_targets.py` and in `catalog_targets`). A grep of both scripts finds no rule for `codescout call doc` or `codescout box`. So an uncommitted ledger write made through the door has no author in the attribution. Session `305b2f32` found it on a real id; here the two name lists were read and the run was not repeated. A box commit keeps the `Session-Id` and `Codescout-Box-Run` trailers, so a committed write has another route. The hooks, skills and guides that teach `doc(...)` calls are listed in [[2026-11-18-where-the-advertised-versus-callable-split-of-doc-goes-and]] (not read here).

**What is not a blocker:** speed. Measured on this host with the release binary: one `codescout call doc` with `get` takes 60 to 72 ms (5 runs); a `codescout py` script with 5 `get` calls takes 350 ms; an empty script takes 28 ms. The MCP `create` row of the same hour shows 39 ms.

**Who can still reach it:** a client with no shell of its own reaches `codescout` through `run_command`, which is an MCP tool. `usage.db` shows `run_command` rows from `claude-code`, `Visual Studio Code` and `codex-mcp-client`. A session that allowed the `doc` tool must now allow `run_command` to run `codescout`, and a verb runs with the user's full rights (`.codescout/harness.md`, section "Safety").

**The alternative, and what it gives up:** keep one `doc` tool in MCP with `action` and one opaque `args` object, and serve the schema on request (`codescout call doc --schema` exists). It frees most of the 18119 schema characters and keeps the usage rows, the guide and the server's store with no new work. It gives up the client's check of argument names, so a wrong name is an error at run time. It also gives only the smaller surface; it does not give composition, where intermediate results stay out of the context. Not built and not measured.

**A possible order:** the nine unused actions first (answer A of the question, 2351 characters, one revert undoes it); then the door records usage; then plan E4c; then the short forms for the four common actions; then the measurement without the builder sessions; then the rest of the tool, or the thin tool, as that measurement says.

**Point 6 is done for the door (2026-11-20, `experiments` at `0a9becf4a`, patch-id `d3b946806ad6` by `git patch-id --stable`).** `door_calls` in `scripts/write_targets.py` reads the input object of `codescout call doc` out of a Bash or `run_command` call (inline in quotes, or a heredoc with a quoted delimiter), and `static_targets` and `catalog_targets` attribute its `rel_path`, `new_rel_path` and ids like the MCP tool's. A door write whose target is not recoverable is a coverage gap. Left unknown on purpose: `@file`, `--project`, a pipe to stdin, an unquoted heredoc, `$` or a backtick in a target field, an unclosed quote. **Not covered:** `codescout py` scripts that call `doc`, `codescout box` verbs (a committed box write has the trailers), and `cd sub && codescout call doc`, which resolves a relative path against the cwd of the call. Tests: `tests/test_door_write_targets.py`; 13 of 14 mutations of the guards are caught, the 14th is equivalent. **Not measured:** how many real door writes in the transcripts of the last 14 days this now attributes; run `scripts/file-provenance.py` over a real corpus before relying on it.

**Point 4 is done for the door and the box verbs (2026-11-21, `experiments` at `72b0156ab`, patch-id `df184898fca9` of `git diff 6c62359e4 72b0156ab` by `git patch-id --stable`; the companion hook is `7f8d970` and `1fbfd67` in the claude-plugins repository, local, not pushed).** `codescout call` and the box verbs take `--text <field> <source>` (source `-` is raw stdin, otherwise a file; the field is a key such as `body` or a JSON Pointer such as `/patch/body`), so a markdown body goes after the command in a quoted heredoc and the shell expands nothing in it. `--encoded` marks JSON made by a script (`jq`, `json.dumps`) and skips the guard against control characters decoded from escapes such as `\t`. `run_command` refuses an unquoted heredoc, or a double-quoted JSON argument that holds a backtick or `$`, in a `codescout call` or `codescout box` command. The taught forms: `create` with a top-level `body`; `update` with `'{"action":"update","id":"…","patch":{}}' --text /patch/body -` (the JSON must already hold a `patch` object; the 50% shrink guard applies) or `--text /patch/body_edits/<i>/content <source>` (the JSON holds `patch.body_edits` with the edit's `action` and `heading`); a box verb with `--text body -`. **Not measured:** how often agents use the form instead of the helper script, and whether the refusal fires on real transcripts; read `usage.db` and the door records before relying on it.

**What would show it is wrong:** after the door records usage, sessions that did not build the script path still do not use it, or the rate of failed `doc` calls rises after an action leaves.
