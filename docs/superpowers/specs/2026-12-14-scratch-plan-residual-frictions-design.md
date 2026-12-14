# Scratch box: plan and residual kinds, a frictions template, a sharper start prompt

**Status:** short design, 2026-12-14. Not yet approved.
**Size:** a small change (three small parts). It extends [[2026-11-21-box-lifetimes-templates-promotion-design]] (D1, D6) and the scratch box built in `docs/superpowers/plans/2026-11-29-scratch-box.md`.

## Intent

A session gets a box for what it needs for a while and git must not hold: its plan, its tasks and what it leaves undone. The session learns at start what the box is and how short its life is. Problems with the box itself reach a permanent place, so the box improves.

The operator did not know `codescout box scratch` existed (2026-12-14). The box is built; the start text does not make a session use it. On 2026-12-14 six open entries stood in three sessions: handovers and todos, no plans.

## What exists (read 2026-12-14)

- Template `scratch` (`src/cli/boxes/templates/scratch/readme.md`): lifetime `scratch`, singleton, kinds `note`, `todo`, `question`, `ruling`. Created by the first `codescout box scratch add`. Built in, so every project that runs codescout has it.
- Kinds are named in three places: the template readme, the `USAGE` string of `src/cli/boxes/scratch.rs`, and the test `the_scratch_template_is_a_singleton_session_box_with_four_kinds` (`src/cli/boxes/templates.rs`).
- The start text is `SCRATCH_SESSION_TEXT` in `hooks/scratch-pointer.mjs` of the `codescout-companion` plugin (another repository). Its comments record that a bare fact moved 0 of 6 fresh sessions and an instruction tied to a step of the task worked.
- `codescout box new` lists no `frictions` template. `quality/frictions` of this repository has its own readme, with an `admit` gate and `scripts/friction-probe.py`; a project outside this one cannot make it with `box new`.

## Goals

1. A session can file a `plan` (the steps of this session) and a `residual` (work it leaves undone) in its scratch box.
2. The start text teaches the kinds, the expiry and the one duty at the end: promote or close.
3. A template `frictions` makes a permanent collection in any project; the scratch readme and the start text name it.

## Non-goals

- Creating the box at session start. The first `add` still creates it. An eager box would leave an empty box for every subagent.
- A `friction` kind in the scratch box. A friction must outlive the session; scratch does not.
- Changing the 14-day expiry, `promote`, or the root view.

## Anti-goals

- A second way to do one job. `residual` promotes into the existing `residuals` template; it does not get its own collection.
- The heavy machinery of `quality/frictions` (admission gate, probe script) in the generic template. A project that wants it adds it.

## Approaches (frictions)

1. **A `friction` kind in the scratch box.** Cheap to write. A friction not promoted dies after 14 days, so what is worth keeping is lost first.
2. **A new template `frictions`: a permanent ledger in git.** The session files there directly. Nothing expires. Costs one template. **Picked** (operator answer via Broca, 2026-12-14).
3. **Only the existing `quality/frictions`.** No new surface, but it exists in this repository only, so it fails "reusable in other projects".

## Decisions

**D1 — Two kinds.** `plan` and `residual` join `note`, `todo`, `question`, `ruling`. `plan` ends `done` or `dropped`. `residual` is promoted (to `runtime/residuals` or a box the project names) or closed. The name `residual` follows the `worklog` template and `residuals`. *My call:* the operator said "reziduuri" and "plan".

**D2 — The template `frictions`.** A built-in ledger, one per project, default address `quality/frictions`. Kind `friction`; fields `severity` (low, med, high) and `tool`; statuses `inbox`, `open`, `fixed`, `wontfix`, `duplicate`. No `admit` gate. In this repository `quality/frictions` stays as it is; the new template does not replace it. *My call:* the field set is the smallest that ranks entries; the builder may add `session`.

**D3 — The start text.** `SCRATCH_SESSION_TEXT` is rewritten as an instruction tied to a step of the task: file a plan when you plan, a residual when you leave work undone, a friction when a call cost you a turn. It states that the box expires 14 days after the session stops, and that `plan` and `residual` entries must be promoted or closed before the end. The text keeps the current byte budget order of magnitude; the builder measures it.

**D4 — The scratch readme.** It lists six kinds and names `codescout box frictions note --tool scratch` as the place for a problem with the scratch box itself.

## Constraints

- Written in English (repository rule). Agent-facing text states the current situation only, with no history.
- The hook text lives in another repository (`codescout-companion`, marketplace `sdd-misc-plugins`). Its change ships on its own release path, after the binary change.
- `./scripts/gate.sh` before completion; targeted tests in a worktree.
- Prompt-surface rule: a behaviour change updates the prompt surfaces in the same change (`src/prompts/README.md`).

## What this costs against the IRON LAW

- Simplicity: one new template. Justified: without it, other projects have no home for frictions.
- Token economy: the start text grows. The builder keeps it as short as the six kinds allow.

## Left to the builder

- Whether the template `frictions` ships a `scripts/note.py` (the `note` verb that attaches failed calls, as in `quality/frictions`) or only the core verbs.
- The exact wording of D3, tested with fresh sessions (the hook's own comments give the method: tie the instruction to a step).
- How a project outside this repository sends frictions upstream (skill `export-feedback` exists).

## Not verified

- That `entry_kinds` is the only place the binary validates kinds for a scratch box (three mentions found by grep; no other `ruling` use in `src/` is a kind list).
- The release path of the companion plugin source repository.
- Whether `box new frictions` can use a default address of `quality/frictions` for a project with no `quality` box.
