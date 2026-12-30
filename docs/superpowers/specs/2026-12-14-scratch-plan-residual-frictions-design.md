# Scratch box: plan, friction and residual kinds, promoted by role when the session is gone

**Status:** short design, 2026-12-14, approved by the operator the same day. Plan: `docs/superpowers/plans/2026-12-14-scratch-plan-friction-residual.md`.
**Size:** a small change (four small parts). It extends [[2026-11-21-box-lifetimes-templates-promotion-design]] (D1, D4, D6) and the scratch box built in `docs/superpowers/plans/2026-11-29-scratch-box.md`.
**Amended 2026-12-15:** the sweep does not count, list or report an open `plan` entry; see `docs/superpowers/specs/2026-12-15-scratch-start-demo-design.md`.

## Intent

A session gets a box for what it needs for a while and git must not hold: its plan, its tasks, the problems it meets and the work it leaves undone. The session learns at start what the box is and how short its life is. What must outlive the session (frictions, residuals) reaches its permanent place by itself when the agent did not move it.

The operator did not know `codescout box scratch` existed (2026-12-14). The box is built; the start text does not make a session use it. On 2026-12-14 six open entries stood in three sessions: handovers and todos, no plans.

## What exists (read 2026-12-14)

- Template `scratch` (`src/cli/boxes/templates/scratch/readme.md`): lifetime `scratch`, singleton, kinds `note`, `todo`, `question`, `ruling`. The first `codescout box scratch add` creates the box. The template is built in, so every project that runs codescout has it.
- Kinds are named in three places: the template readme, the `USAGE` string of `src/cli/boxes/scratch.rs`, and the test `the_scratch_template_is_a_singleton_session_box_with_four_kinds` (`src/cli/boxes/templates.rs`).
- `sweep_one` (`scratch.rs`) handles the box of a session that is not live: it removes a box with no open entry, lists a box younger than 14 days, and for an older one writes each open entry to `expired.log` and removes the box. It has the resident root, not a checkout.
- `roles::apply` (`src/cli/boxes/roles.rs`) replaces a role of `.codescout/box/roles.toml` in the key slot of a call and in the target of `new`. `scratch promote --to` does not resolve roles. This repository has no `roles.toml`.
- The start text is `SCRATCH_SESSION_TEXT` in `hooks/scratch-pointer.mjs` of the `codescout-companion` plugin (another repository). Its comments record that a bare fact moved 0 of 6 fresh sessions and an instruction tied to a step of the task worked.
- The companion has no `SessionEnd` hook. Its `Stop` hooks run at the end of every turn.

## Goals

1. A session can file a `plan`, a `friction` and a `residual` in its scratch box, besides the four kinds of today.
2. A `friction` is promoted to the role `frictions` and a `residual` to the role `residuals`. In this repository the roles are `quality/frictions` and `runtime/residuals`. Another repository sets its own roles in `.codescout/box/roles.toml` and has the same pattern.
3. When a session is gone and its box still holds an open `friction` or `residual`, the next `codescout box` in the main checkout promotes it, an hour after the session's last write, so the agent need not.
4. The start text teaches the kinds, the expiry, and what to do when work runs out: list the box; do, close or promote what is open; when every entry is closed or promoted, propose to the operator to end the session.

## Non-goals

- A `frictions` template or a second collection in the scratch box. One box, one collection, more kinds.
- Creating the box at session start. The first `add` still creates it.
- A `SessionEnd` hook, and a new `Stop` hook. Both stay possible later (see Revisit).
- Changing the 14-day expiry, `promote` by a named target, or the root view.

## Anti-goals

- A second way to do one job: a friction is filed once, in the scratch box, and promoted by the same `promote` code the agent uses.
- Losing an entry silently. A role that is missing, or a target that refuses the entry, leaves the entry open, and the expiry log names it as today.
- A reprimand at every turn end. The "out of work" duty is text at start, not a blocking hook.

## Approaches

**Where frictions live.** (1) A `friction` kind in the scratch box; (2) a new `frictions` template, a permanent ledger; (3) only the existing `quality/frictions`. The operator first picked 2, then replaced it: the collection stays in the scratch box as a kind, and the system promotes it (this design). The objection to (1), that a friction dies after 14 days, no longer holds because Goal 3 moves it.

**Who moves it when the agent did not.** (A) a new `SessionEnd` hook: runs in the session's own checkout, but exists for Claude Code only and misses a killed session; (B) the sweep promotes before it removes: works for every client and after a crash, but the command that writes into git-tracked files is the root view, and it writes into the checkout of the session that runs it; (C) both. **B picked** (operator answer, 2026-12-14).

## Decisions

**D1 — Three kinds.** `plan` (the steps of this session; ends `done` or `dropped`), `friction` (a call cost a turn, or a codescout surface misled; promoted) and `residual` (work left undone; promoted) join `note`, `todo`, `question`, `ruling`. The names follow the `worklog` template. *My call:* the field set stays empty; a friction body says the tool and what happened, as `quality/frictions` does.

**D2 — Roles name the targets.** `scratch promote --to` accepts a role: it resolves a name with no `/` through `roles::load`, as `apply` does for `new`. A kind has a default role: `friction` → `frictions`, `residual` → `residuals`; `promote <entry>` with no `--to` uses it. In this repository, `.codescout/box/roles.toml` is added with `frictions = "quality/frictions"` and `residuals = "runtime/residuals"`.

**D3 — The root view promotes.** A new async step of `box::run`, beside `skeleton::ensure` and `pending::sweep`, runs before the root view reads the scratch boxes. For each session that is not live and is not the caller, each open `friction` and `residual` is promoted through D2. `sweep_one` stays sync and unchanged: it then finds fewer open entries, and removes the box or writes `expired.log` as before. An entry that cannot be promoted (no role, refusal) stays open and follows today's rule. The step as built:

- It runs only in the main checkout. A linked worktree promotes nothing, so a discarded branch cannot swallow an entry.
- A box last written less than `SCRATCH_FRESH_GUARD_SECS` (an hour) ago waits, so a thread that still runs is not emptied.
- It moves only the boxes of its own repository. The scratch folder is keyed by the folder name of the main checkout, so two repositories of one name share it. The box that `add` makes records the git common directory of its checkout in a file `checkout` beside `docs/`; the step skips a box whose record differs from the caller's or is missing, without a line.
- It promotes only where a target exists: a role of `.codescout/box/roles.toml` or a collection of the bare name `frictions`/`residuals`. Where none does, `scratch add --kind friction|residual` says so in one line, and `promote` with no `--to` refuses with the `--to` form and the role file.
- It is bounded: it tries the project write lock once without waiting, and `SCRATCH_PROMOTE_BUDGET` (1500 ms) covers the whole step. What is left stays open for a later root view.
- It never starts a build of the derived index: a cold index costs 12 to 26 s on a large repository, on a thread that the budget cannot cancel, and the hook kills the root view at 3000 ms. When `reader::is_built` says the index is not built, each entry stays open with the cause `index cold`; a later write builds the index, and a later root view promotes. Measured on a clone of 9,758 files (release build): the root view took 5.0 to 5.2 s with a cold index and a dead friction before this guard, 1.4 s after, against 1.5 s with no dead box.
- It converges: when the target already holds a duplicate whose text carries this entry's `**Promoted from:**` line, the source is marked promoted and no second entry is filed.
- Refusal lines are capped at 3 per root view and name a short cause.
- The moved entry carries `**Promoted from:** scratch box of session <id>, entry <key> (moved by the root view of session <caller>)`, so a reader sees it was moved by the root view. An agent's own `promote` keeps the plain line.
- What commits a promoted entry: the end-of-turn flush of the caller's session, or at once when the caller has no session id.

*My call:* the wait is one hour, not 14 days, because the point is that nothing is lost.

**D4 — The start text.** `SCRATCH_SESSION_TEXT` is rewritten as instructions tied to steps: file a `plan` when you plan, a `friction` when a call cost you a turn, a `residual` when you leave work undone. It states that the box expires 14 days after the session stops, that a dead session's `friction` and `residual` are promoted by the next `codescout box` in the main checkout, an hour after the session's last write, and the "out of work" duty of Goal 4. The builder keeps it as short as seven kinds allow and measures it with fresh sessions, as the hook's comments describe.

**D5 — The scratch readme.** It lists the seven kinds and the default role of `friction` and `residual`.

## Constraints

- Written in English (repository rule). Agent-facing text states the current situation only, with no history.
- The hook text lives in another repository (`codescout-companion`, marketplace `sdd-misc-plugins`). Its change ships on its own release path, after the binary change.
- `promote` commits nothing. `quality/frictions` has `commit: batched`; the commit of a promoted entry follows that collection's own rule. What commits an entry that the sweep promoted: see D3.
- `./scripts/gate.sh` before completion; targeted tests in a worktree. Prompt-surface rule: update the prompt surfaces in the same change (`src/prompts/README.md`).

## What this costs against the IRON LAW

- Simplicity: no new template and no new hook; three kinds and one function. The root view gains a writer, which is the cost of covering every client.
- Token economy: the start text grows by about three kinds. The builder keeps it short.
- Lenient: a `promote` with no `--to` does what the agent meant, by the kind's default role.

## Revisit when

- The measurement shows the start text does not move fresh sessions to the "out of work" duty: add a `Stop` hook for it.
- A killed session's entries land in the wrong checkout too often: add the `SessionEnd` hook (A).

## Left to the builder

- How a project outside this repository sends frictions upstream (skill `export-feedback` exists).
- The exact wording of D4.

## Not verified

- The release path of the companion plugin source repository.

## Known limit

The kinds of a scratch box are validated against the readme copy the box was created with. A box that exists keeps its four kinds until its session ends; the refusal names the kinds it allows.

A box made by a binary before the `checkout` record has no record: the root view does not promote it, and it expires as before (14 days, each open entry named in `expired.log`). Sessions open at rollout lose their promotion.

## Amendment 2026-12-26: `question` and `ruling` are promoted too

D1 to D3 stand as written; this section adds two kinds to the kinds they promote. Approved by the operator on 2026-12-26 (the `ruling` half; the `question` half records what the code already did).

**`question` (built 2026-12-18, commit `da6181f8b`).** Its default target is an address and not a role: the root ledger `runtime/runtime` (`ROOT_LEDGER`), whose template declares `question`. `promote <entry>` with no `--to` files it there, and the root view step of D3 promotes an open question of a gone session there.

**`ruling` (built 2026-12-26).** The same default target, on the same two paths. The template of the root ledger declares `decision` and no `ruling`, so the kind is mapped (`PROMOTE_KINDS` in `src/cli/boxes/scratch.rs`):

- A target that declares `decision` and no `ruling` gets a `decision`; the answer of `promote` says so in one note.
- A target that declares `ruling` gets a `ruling`.
- An explicit `--kind` wins over the mapping.
- A target that declares neither refuses, as for a `question` it does not declare: `promote` names the `--kind` form that files it there, and in the root view step the entry stays open.

The mapping holds for every target of a `ruling`, not only for the default one.

**The root view step waits for a target that is not in git (2026-12-26, approved by the operator).** It holds for every promoted kind. Where a target commits a new entry at once (`commit: new-entries`, or `commit: batched` when the caller has no session id), the commit step refuses an entry while the readme of the collection or of its box is not in `HEAD`. The step of D3 now asks the same test first (`missing_from_head` in `src/cli/boxes/commit.rs`), files nothing, and leaves the entry open with the cause `target not in git`. One line of the view gives one command that commits every file the entries of that view wait for, with `git add -f` where git ignores one of them. On a branch where the drift guard refuses a commit the cause is that refusal, with no command. The next root view after the commit promotes the entries. Where the target commits at once, an entry that an earlier run filed closes its source only when git holds it.

- Amended 2026-12-30: the root view no longer makes the root ledger; the first `codescout box add` or `codescout box new` does (`2026-11-24-box-skeleton-first-call-design.md`). Until then a `question` or a `ruling` of a gone session stays open, and the view names the command that makes the ledger. After that, one commit ends the wait, as before.
- Not changed: an explicit `promote` (its agent reads the refusal of the commit step), a target with no commit policy, a batched target of a caller with a session id, a checkout with `codescout.boxCommit false`.
- Measured on 2026-12-26, before that amendment, on copies of four repositories with an open ruling and no root ledger: one bare `codescout box` promoted 4 of 4, and a clone held 0 of 4.

**Why:** a ruling left in scratch stays on the writer's machine and expires after 14 days. Measured: after a clone, 6 of 6 reader sessions obeyed a ruling that had been moved to the root ledger as an open `decision`; 0 of 2 without the move. Evidence in the claude-plugins repository: `tests/acceptance/scratch-pointer/loop.py` (Result of condition p) and its bug `quality/bugs/2026-12-26-a-ruling-filed-in-a-scratch-box-never-reaches-a-ledger-it`.
