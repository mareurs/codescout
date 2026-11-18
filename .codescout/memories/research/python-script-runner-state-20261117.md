# Python script runner (`codescout py`): execution state (written 2026-11-17, read this first after a compaction)

Written by the controller session `305b2f32-c048-42f9-a16d-0fdd4ef56073` (account `.claude`). The operator chose subagent-driven execution on 2026-11-17. Nothing is pushed. Nothing is merged into `experiments`.

## What this is
Agents run Python scripts that call codescout `doc` actions as functions, through the CLI, so the feature works in any harness with a shell (Codex too, no code mode). Three parts:
- `codescout call doc '<json>'` runs the MCP `doc` tool's own `call` (src/cli/call.rs).
- `codescout py` keeps a venv under `.codescout/venv/` (lazy, once, committed manifest `.codescout/py/requirements.txt`) and runs a script in it (src/cli/py/{mod,env,run}.rs, helper module src/cli/py/codescout.py embedded in the binary).
- `run_command` children get `codescout` on PATH (Task 5), plus a pull-only `get_guide("scripting")` (Task 6).
Project 2 (removing `doc` actions from the MCP surface) is NOT started; it waits for a usage measurement.

## Where everything is
- Spec (approved): `docs/superpowers/specs/2026-11-17-python-script-runner-design.md`, id `b2b59212e0646e0b`. § Amendments from plan reconnaissance is the current design where it differs from older sections.
- Plan: `docs/superpowers/plans/2026-11-17-python-script-runner.md`, id `96b2221d75b930a4`, status `active`, seven tasks.
- Worktree: `/home/marius/work/claude/codescout/.worktrees/script-runner-20261117`, branch `feat/script-runner-20261117`, created from `experiments` at `93416e385`.
- SDD ledger (git-ignored scratch, the recovery map): `<worktree>/.superpowers/sdd/2026-11-17-python-script-runner/progress.md`. Briefs, reports and review packages are in the same directory. Trust the ledger and `git log` over memory.
- Skill: `superpowers:subagent-driven-development` (its `references/resuming.md` says how to resume from a ledger).

## Task status (commits in the worktree)
- Task 1 door `codescout call`: complete. `f7ed18296`, fix `6ab792bbc` (shared `RecoverableError::to_body`).
- Task 2 helper module: complete. `42974bdd0`, fix `65c2d0c16` (`find_iter` pages on `more_in_scope`), fix `9cfcb2e7d` (server `find.rs`: twin exclusion before limit/offset).
- Task 3 environment `env.rs`: complete. `aa3226b44`, fixes `c815571c7`, `ce41f091d`.
- Task 4 runner `codescout py`: implemented `8c30406ef`; review found 2 Important (spawn-failure message must name `codescout py sync`; `main.rs:371-378` debug-flag peek reads a script's `--debug`). **Fix round 1 of 5 is IN FLIGHT**: implementer agent `a46fa98adfeb636d9` (sonnet), FIX_BASE `8c30406ef969d678711f138b23446817d1f22667`. Its report arrives as a message plus a task notification.
- Tasks 5, 6, 7: not started.

## What to do next, in order
1. When agent `a46fa98adfeb636d9` reports: check the "Fix round 1" section of `task-4-report.md` has covering tests, command and output (RED then GREEN). Run `bash <skill>/scripts/review-package <plan> 8c30406ef969d678711f138b23446817d1f22667 HEAD` from the worktree; dispatch the scoped re-review (re-review-prompt.md; model opus; brief it to load `codescout-companion:reconnaissance`, never to call `workspace(activate)`, to pin `workspace=<worktree>`). Ledger line `Task 4: fix round 1/5 ...` then `Task 4: complete (commits ce41f09..<head>, ...)`.
2. Task 5 (`src/tools/self_path.rs`, PATH link directory in `invocation_context::apply_to_shell`, `classify_slow_command` gets `codescout py `): consumes `crate::util::self_exe::self_exe()` (created in Task 4). The existing test `native_formatter_sanitizes_the_actual_shell_environment` must pass UNCHANGED; if it needs an edit, stop and report.
3. Task 6 (`src/prompts/guides/scripting.md`, pull-only topic, one line in the server instructions, enum value; budget red = trim, never raise). The guide must say: exit code 70 marks a runner failure (the `codescout py:` prefix is also used for progress lines); a one-off script goes on stdin, a kept script under `.codescout/scripts/`; the helper returns the tool's JSON unchanged; `find_iter` refuses semantic filters; a script has the user's full rights.
4. Task 7: a subagent does steps 1-2 only (gate, ignored uv test). Steps 3-6 are the controller's with the operator: `./scripts/rb.sh`, the operator types `/mcp`, a live script through `run_command` in a scratch git repo under the session scratchpad, check `usage.db` `tool_calls.input_json` for `codescout py`, update the bug file `a90527442fa36089` (the door stamps the audit verb, the `doc <verb>` CLI commands still do not) and announce (`session-bridge:announcing-changes`).
5. Final whole-branch review (read `references/final-review.md`; most capable model), triaging the deferred Minor findings in the ledger (list: "FOR THE FINAL REVIEW" lines). Then `superpowers:finishing-a-development-branch`: the operator decides the merge into `experiments` (never push; never merge without the operator's word).

## Rulings in force (full text in the ledger)
R-1 setup lock = `fs4` flock on `<container>/setup.lock`, 300 s, no holder record. R-2 `PyArgs`/`run` in `py/mod.rs`, logic in `py/run.rs`. R-3 `self_exe()` in `src/util/self_exe.rs`. R-4 alias test asserts equal outcomes for `query` and `semantic`. R-5 `rekey_prefix` docstring uses `**{"from": ...}`. R-6 Task 7 steps 3-6 are the controller's. Later: `find_iter` rule = continue iff `hints.more_in_scope` > 0, `offset += page`, page 1..500, error past offset 100000, refuse semantic/query/q; `ensurepip` before every pip install is ACCEPTED (spec amended); the `codescout py:` prefix stays on progress lines; the server `find` root-cause fix was accepted although it is outside Task 2's files.

## Bugs filed (all on `experiments`, none fixed there yet)
- `a90527442fa36089` CLI `doc` verbs skip the audit-verb stamp (low; the door stamps it; update in Task 7).
- `1e665fdadfd8bf4d` `more_in_scope` undercounts by the twins before the offset in a worktree session (medium). FIXED on the branch at `9cfcb2e7d`; close it with Fix provenance after the merge.
- `d4c282f43169de50` `find` orders by `updated_at` alone, so offset paging can repeat or skip rows with equal timestamps (medium, unverified). Candidate fix: `ORDER BY updated_at DESC, id` in `src/librarian/catalog/find.rs:28`. It affects `find_iter` correctness: raise it with the operator at the end.
- `3da0c4251d56a2b9` other `find` hints still count twins in a worktree session (low, unverified).

## Process lessons from this run
- Implementer subagents called `workspace(action="activate")` on the worktree and moved the server's default project. After every subagent, check that `run_command` with a worktree-relative `cwd` still works (it fails when the default moved); if it moved and nothing runs, `workspace(activate, path="/home/marius/work/claude/codescout")`. Every brief says: never activate; pin with `workspace=<abs path>`.
- Implementers on `sonnet`; task reviewers and fix re-reviews on `opus` (the operator's standing rule), each told to load `codescout-companion:reconnaissance` and to write no tracker entry. Every review round found a real defect; the first rulings of mine were wrong once (the `more_in_scope` premise): verify a reviewer's claim at the bytes before ruling.
- Commits in the MAIN checkout (spec, plan, bug files, this memory) follow `docs/conventions/shared-checkout-commit-sequence.md`: `git add <paths>`, `git diff --cached --name-only`, `git diff --quiet -- <paths>`, `git commit -m ... -- <paths>` with `Session-Id: 305b2f32-c048-42f9-a16d-0fdd4ef56073`; other sessions' staged paths are in the index, so always commit by pathspec.
- Commits in the worktree are made by the implementers, by path, with the same trailer.

## Items for the operator in the final report
Signal handling in `codescout py` (Ctrl-C, SIGTERM to the runner only; the `run_command` process-group kill covers the agent path); Windows is untested (canonical `\\?\` paths into `python -m venv`/`uv`/`pip` unverified); bug `d4c282f43169de50`; project 2 waits for the `usage.db` measurement; the Task 7 live check needs `/mcp`; the 7+ deferred Minors per task in the ledger.
