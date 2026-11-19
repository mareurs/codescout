# Python script runner, the boxes and the ledger refactoring: state (rewritten 2026-11-18 late evening; read this first after a compaction)

Controller session `305b2f32-c048-42f9-a16d-0fdd4ef56073` (profile `.claude`, registry name `codescout-99`). Everything below is merged into `experiments` (local); NOTHING is pushed. `experiments` head when this was written: `d2ce04eed` (2026-11-19).

## Where the open items live: two boxes
- Backward-looking: the stream `docs/trackers/streams/residuals/` (`codescout box residuals`): what a finished step left open. Kinds: residual, measurement, finding, script, decision. Verbs: `add`, `measure-usage`, `check`.
- Forward-looking: the ledger `docs/trackers/ledgers/horizon/` (`codescout box horizon`): directions, ideas, experiments, questions, decisions for the box and ledger system. Verb: `add`. Built by the peer session `65d9443f` (registry `codescout-de`, profile `.claude-stef`).
- File an entry: `codescout box <key> add < entry.json` (`entry_kind`, `title`, `body`, optional `status`, `fields`). One commit per run, by a private index. A markdown body in JSON: build the JSON with a small Python script from files, never inline in a shell argument.
- Annotate an entry: `doc(update)` with `patch.body_edits` `{action: "edit", heading: "^", old_string, new_string}` (entries have no headings), then commit with `git add <paths>`, `git diff --cached --name-only`, `git commit -m ... -- <paths>`.

## Project 2 (taking `doc` out of the MCP surface): staged, owned by the peer for step 1
- Decision (horizon): `2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first`. Order: step 1 the door records usage; step 2 the nine unused actions leave the MCP list; the rest after a measurement without the builder sessions. My question `...how-much-tool-surface-headroom...` is adopted.
- Step 1 plan: `docs/superpowers/plans/2026-11-18-door-records-usage.md` (`21a4eb43b`). Per the peer's message: it touches `src/cli/call.rs`, `src/usage/mod.rs`, new `src/usage/door.rs`, one test in `src/usage/db.rs`, `tests/cli_call.rs`; its Task 3 touches `.codescout/scripts/residuals/measure-usage.py`, its test and `docs/PROBES.md`. Not built when this was written (no branch yet). Door rows will be `tool_name 'call:doc'` with a `cc_session_id` without suffix (ruling R8).
- Step 2 has no plan. The peer will not touch `src/server.rs` or `artifact.rs` before step 1 lands and asked me to scout them. I did (horizon experiment `2026-11-18-where-the-advertised-versus-callable-split-of-doc-goes-and`).
- **I owe:** the `measure-usage` fix: count root sessions (the part of `cc_session_id` before `/`) and invocations (not phrase mentions), window computed from now, rate per day from the first invocation. The operator said on 2026-11-18 to let time pass before measuring again, so do NOT start it unasked. The peer's Task 3 waits for it, or we agree who edits first.

## Verified facts about project 2 (all in horizon entries and residuals findings)
- Surface at `43b818729`: 57444 of 57574 characters, headroom 130 (the old residual said 5). `doc` is 19601 (description 1482, schema 18119); `librarian` is 10178. Per-action cost: experiment `2026-11-18-what-each-doc-action-costs-in-the-mcp-tool-surface-per` (nine actions with at most 3 calls free 2351 characters; the schema is shared, so params read by two actions stay).
- The callable list and the advertised list are one list: the `action` enum of `Artifact.input_schema()` (refusal at `src/librarian/tools/artifact.rs:541`). The door (`src/cli/call.rs`) and `--schema` read it too. Deleting an action from the enum kills it at the door. Split: subtract in `advertised_mcp_tools` (`src/server.rs:918`, what `list_tools` returns) and make the budget helper `advertised_surface` (`:5900`, re-derives today) call it. The test `every_advertised_action_reaches_a_dispatch_arm` (`artifact.rs:1249`) already refuses an enum edit (floor of 18 actions). Not built.
- Removing the whole `doc` tool from the MCP list needs no door change (the door uses `all_tools()`, `src/librarian/tools/mod.rs:664`). Its cost is teaching: four companion hooks, three skills, three guides, and write attribution (`scripts/file-provenance.py` `catalog_targets` resolves `doc` writes only for the MCP tool names; a write through the door or `codescout box ... add` gets no author; run on a real id).
- Usage unit: `cc_session_id` is `<session>` or `<session>/<agent>`. In 14 days 832 ids are 97 root sessions; `doc` comes from 52 root sessions; six roots make 75.8% of the calls; `get` 44, `find` 42, `update` 42, `create` 39 of 52. A text match on `codescout py|call doc|box` counts mentions: 71 invocations of 139 rows, from 3 root sessions, all directed by the operator (builder, box live check, horizon designer). No undirected session ran a script yet; the path is 1.4 days old. The filed measurement in residuals is superseded by the finding `...the-usage-measurement-counts-subagent-ids-as-sessions-and`.

## What exists (merged into `experiments`)
- The door `codescout call doc`, the runner `codescout py` (venv outside the checkout), the link directory on PATH in `run_command` children, the guide `get_guide("scripting")`. Spec: `docs/superpowers/specs/2026-11-17-python-script-runner-design.md`, last section = current design and Known limits.
- Residuals wave (`c204a1f66`): manifest include lines refused, SIGINT/SIGTERM/SIGHUP forwarded. Runner output loss (`106452a11`, merged `05a85ed15`): the runner's own lines go through `src/cli/py/out.rs`; stderr is lost whatever the error, stdout loses only `BrokenPipe` and any other error exits 70; seven tests, fifteen mutations killed; the residual is closed. `/tmp` inode leak mitigated by a sweep in `scripts/gate.sh` (`ec6b6e889`); the leak is still created by each test process. Windows lane repaired (`60cd2553d`; tracker `WIN-38`).
- The residuals box (`1b24c2173`); the horizon ledger and its `add` verb (peer).

## Not done, and whose it is
- Step 1 of project 2 (the peer). Step 2 plan (nobody yet). The `measure-usage` fix (me, deferred by the operator).
- No live run on Windows; CI windows-gnu not read on a fixed head; whether `codescout box` is meant for Windows is the box owner's call (session `codescout-e9`, `9ba5c9a4`).
- Open bugs: `3da0c4251d56a2b9` (find hints count main twins in a worktree session), the CLI doc verbs skip the audit stamp, `8c079ea350fba9a6` (`edit_code` insert before a function leaves a blank line after an attribute).
- The non-Linux signal path was never compiled. `codescout call` drops every stdout write error (`src/cli/call.rs:203-204`, residuals finding `2026-11-19-codescout-call-drops-every-error-of-its-own-stdout-write-a`); step 1 of project 2 touches that file, so it waits for it.
- Not read in the scout: what `is_destructive` (`src/librarian/adapter.rs`) protects and whether the door has an equivalent.

## How to work here (procedures that held)
- Integration: worktree off `experiments` (`git worktree add .worktrees/<name> -b <branch> experiments`), edit there, commit, run `./scripts/gate.sh --check` detached (`setsid nohup bash -c '...' &`, log in `/tmp`, wait with `until grep -q GATE_EXIT`), merge `experiments` into the branch, re-gate when the delta touches code (`git diff --stat <gated> HEAD -- src scripts tests crates Cargo.toml Cargo.lock` empty for a docs-only delta), then `git merge-base --is-ancestor experiments <branch>` and `git merge --ff-only <branch>` in the main checkout, then `scripts/worktree-remove.sh .worktrees/<name>` and `git branch -d`. `experiments` moved between gate and fast-forward in three of four integrations. Merging into `experiments` needs the operator's word (menu 1/2/3); never push.
- Commits in the shared checkout: `git add <paths>`, `git diff --cached --name-only` (other sessions' staged paths sit in the index), `git commit -m ... -- <paths>`. Never an index commit.
- `doc`, `edit_file` and `memory` writes in the main checkout need `workspace="/home/marius/work/claude/codescout"` pinned when a worktree workspace is active.
- `run_command` refuses a pipe followed by `;`/`&&`, a loop with a pipe, `sed -i` and `cat` on source, and `rm -rf` without an `@ack_*` handle; a `/mcp` kills the server's background jobs.
- A Windows result is evidence for the tree it ran on. A compile error in the lib test target hides the lints behind it.
- Reviewers: Opus, told to load `codescout-companion:reconnaissance` and `buddy:security-ibex`; the fix loop resumes the implementer.
- Peers: the skill `reaching-peer-sessions` is not installed under that name here. Used: `session-bridge list_sessions` (registry), then `/proc/<pid>/environ` `CLAUDE_CONFIG_DIR` plus `$dir/sessions/<pid>.json` `sessionId` to verify the socket, then `SendMessage to: uds:/run/user/1000/cc-socks/<pid>.sock`. Re-derive at use; never cache the pid.

## SDD ledger (git-ignored)
`<main checkout>/.superpowers/sdd/2026-11-17-python-script-runner/`. Trust the ledger and `git log`.

## Lessons
- Subagents must never `workspace(activate)`; pin `workspace=<abs>`.
- The live check found what 5 review rounds did not: run the real shape, not only the tests.
- A measurement has a unit: check it against the data before filing (`cc_session_id` has a subagent suffix; a text match counts mentions; a control that returns the same empty answer as the test case proves nothing, as with `static_targets` on a `doc` call).
- A guard written as "keep this in step with X" is a copy waiting to drift: make the gate call X.
- Merging `experiments` into a branch can push the tool-surface budget over: re-run the gate after every merge.
- A worktree that a call pinned with `workspace=` starts a rust-analyzer mux, and this session's MCP server keeps a client connected to it (`ss -xp` showed my server as the only client). `scripts/worktree-remove.sh` refuses until `workspace(post_compact=true)` closes the client and the mux idles out (180 s). `scripts/mutation-probe.sh` leaves `<worktree>.worktrees/mutation-slot-0`: remove it with the same script once its status is clean.
- Killing a gate (`kill -TERM -- -<pgid>` of the `setsid` group) leaves test orphans such as a `while [ ! -e …heartbeat…]` loop in the gate's tmp directory: find them by the directory name and stop them by pid.
