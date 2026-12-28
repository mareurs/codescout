---
anchors:
- src/cli/doc.rs#through_the_door sha256:01abdf95c9bfe523b73601245eecd27d66a4e26be864a0d31c5fc2f89854b98e
- src/cli/doc.rs#print_short_form sha256:a62af065432310b2a2a661c727e087ae76b87c0da500d60196eec437fb036e75
- src/cli/call.rs#run_recorded sha256:12f0bd034498a7f52bb18568c156c96956edf2095e77cc48f53d6c30cde7826c
- src/util/path_security.rs#door_shell_hazard sha256:069c2ef951505dedae161432201a6399654f8311e60c541ef860d44257f24498
---

# The short form of the common doc work: `codescout doc get|find|create|update` through the door's path

Date: 2026-11-21. Status: draft, waiting for the operator's approval.
Direction entry: `ca4252690040e892`, point 5 ("the common work has a short form").

## Intent

Root sessions that use `doc` call `get` (44 of 52), `find` (42), `update` (42) and `create` (39) most. Before the `doc` tool leaves the MCP surface, an agent needs a short, checked way to do these four from a shell, a script or a box. The agent that has a shell, scripts, boxes and skills must find it natural. The removal of the tool must also be measurable.

## What exists (read 2026-11-21, not run)

`codescout doc get|find|create|update` exists and mirrors the MCP names. It takes `--body -` and `--body @file` (raw text). `clap` checks its flag names. But it is a second path:

- `src/cli/doc.rs` (`run_get` and the others) calls the tool functions below `Artifact::call`. It records no `usage.db` row. Today `call:doc` has 429 rows from the door and none from this CLI.
- It adds no guide at the first call (the door does, in `call_tool`, `src/cli/call.rs`).
- It prints a table unless `--json` is given. The door always prints JSON.
- Bug `a90527442fa36089` (fixed) stamped the audit verb. Its `unverified` field says `name_the_target` and `[[key]]` resolution are still skipped. Not run.
- Callers of the current output: `tests/cli_doc.rs`, `tests/cli_write_lock.rs`, `scripts/run-artifact-bench.py`, the companion's `hooks/goal-stop-hook.mjs` (all pass `--json`), `scripts/pre-commit-ledger-counts.py` and `scripts/rb.sh` (teach the command in a message). Not checked: callers outside this repository and the companion.

## Goals, non-goals, anti-goals

Goals:

- The four verbs run the same code as `codescout call doc`, so they record usage, add the guide, stamp the audit verb and resolve keys like the door.
- An agent gets JSON without a flag. A person at a terminal still gets the table.
- The short form is measurable apart from the JSON form.
- The short form has the same safe path for a markdown body as the door.

Non-goals: the other verbs (`move`, `link`, `graph`, `state-at`, `event`, `augment`, `refresh`) stay as they are; no change to the flag names; no removal of the `doc` MCP tool; no new `--text` flag (`--body -` already reads raw text).

Anti-goals: a change that breaks a machine caller that passes `--json`; two write locks taken in one process.

## Approaches

1. **Route the existing verbs through the door's path.** One implementation. The risk is a behaviour change for callers of the table. **Chosen** (operator, 2026-11-21).
2. Add short forms to `codescout call doc`. Two CLI surfaces with two flag vocabularies. Rejected.
3. Add nothing; teach the JSON one-liner. No measurement gain, no check of argument names. Rejected.

## Design

D1. **Scope.** `get`, `find`, `create`, `update`. Each builds the MCP argument object (`{"action":"get","id":…}`) from its flags and runs it through a function that holds the tail of `call_tool` (record, write lock for a write, `run_tool`, guide), returning the `Value`. `call_tool` keeps its checks of raw JSON and calls the same function. The builder decides the exact seam. The existing audit-stamp seam of `create` and `update` is replaced, because `Artifact::call` stamps. The write lock is taken once.

D2. **Output.** JSON when `--json` is given or stdout is not a terminal; the table on a terminal. The `_guide` text goes into the JSON answer as the door does; in table mode it prints after the table. (My call: the choice "JSON always" would remove the table for people; the terminal test already exists for colour.)

D3. **Recording.** The row is `call:doc`, as the door's. Its `_door` object gains `"via":"doc-verb"` so `measure-usage.py` can count the short form apart from `codescout call doc`. `measure-usage.py` gets one more count.

D4. **Safe body.** The `run_command` gate (`door_shell_hazard`, `src/util/path_security.rs`) and the companion hook `door-shell-guard.mjs` also judge `codescout doc create|update`: an unquoted heredoc is refused, and so is a double-quoted `--body` value that holds a backtick or `$`. (My call: otherwise the short form reopens the trap that point 4 closed.) *(Amended 2026-12-28: the exemption of D5 in `2026-11-21-door-text-fields-raw-design.md` applies here too, so a command whose only expansions are names it sets itself runs. Reason: 109 refusals in 30 days, 0 live backticks; 68 of them pass now; the exemption does not read where a heredoc ends, so it stays safe when it is wrong about that.)*

D5. **Teaching.** The door line of `.codescout/system-prompt.md` names the four short forms with one example each (`codescout doc get <id> --heading "## A"`, `find --kind … --semantic …`, `create … --body -` with a quoted heredoc, `update <id> --body -`) and keeps the JSON form for every other action. The scripting guide stays within its cap (2150 bytes; it is 2117).

## Tests that pin it

- Each of the four verbs, run on a fixture, gives the same answer as the door for the same input.
- Each of the four verbs leaves one `call:doc` row with `_door.via` equal to `doc-verb`; a failed verb leaves a failed row.
- Stdout not a terminal gives JSON; `--json` on a terminal gives JSON.
- `create` and `update` with `--body -` keep the bytes of the body.
- A write from a verb waits for the write lock once (`tests/cli_write_lock.rs` stays green).
- `tests/cli_doc.rs` stays green (it passes `--json`).
- The gate refuses a live backtick in an unquoted heredoc or a double-quoted `--body` of a `codescout doc create` command, and accepts the quoted forms and an unquoted heredoc with nothing to expand.

## What is left to the builder

The seam in `call.rs`; how `find` keeps its embedder check (`semantic_search_needs_an_embedder`); the exact words of the teaching line.

## Not measured, not checked

How often agents use the short form (the 14-day measure covers it); that `name_the_target` and key resolution change nothing for the four verbs in practice (the tests above run them, no more).
