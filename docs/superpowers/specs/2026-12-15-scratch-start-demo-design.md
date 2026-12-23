# Scratch start demo: the hook makes the box and shows it

Status: built and released in `codescout-companion` 1.27.3 and 1.27.4. Amended 2026-12-17: the seed runs on every `source`, and the text is longer (see § Amendment 2026-12-17). Small change across two repositories.

**Superseded 2026-12-23** where it says that the hook files an empty plan and that a box with only open plans goes after an hour: the hook files nothing, one start text asks for a plan with its body before the first change of every task, and such a box stays 14 days. Of 54 headless sessions, 0 of 6 saved a plan with the text of this spec and 23 of 24 with the new one (`tests/acceptance/scratch-pointer/plan.py` in `claude-plugins`).

## Intent and why

A session learns `codescout box scratch` from one paragraph of prose at session start. A simulation on 2026-12-15 (six fresh `claude -p` sessions, sonnet; measurement in the root ledger, key `2026-12-15-scratch-start-text-measured-0-of-6-fresh-claude-p-sessions`) showed that the text reaches the model and is quoted back, yet 0 of 6 sessions ran any `box scratch` command. The Prompt Hamsa audit of the same text (box `prompt-hamsa`, key `2026-12-15-scratch-start-text-the-duty-to-list-an-empty-box-is-moot-the`) names three gaps: no trigger tied to a step of the task, no stated reader, and an end-of-work duty ("list the box") that is moot when the box is empty.

The operator asked that the start hook create the box itself, as the session's first action, and show the model the command it ran and what the box holds. A worked example replaces prose: a model copies a demonstration, and a box that already holds an entry gives the end-of-work duty something to close. The operator chose variant 2 (the hook files one open `plan` entry) and approach B below.

## Goals

1. At a fresh session start the hook runs `scratch add --kind plan --title "Plan of this session"` and `scratch list`, and injects the commands with their real output.
2. The injected text tells the model, in steps of its task, what to do next: close the plan when the task is done; before the final answer file each undone step as a `residual`.
3. A seeded plan costs later sessions nothing: it is not counted, not listed and its box leaves without a line.

## Non-goals and anti-goals

- No new verb, no `SessionEnd` or `Stop` hook, no change to how `friction` and `residual` are promoted.
- No seed in a subagent. (Amended 2026-12-17: the seed also runs on `resume`, `compact` and any other `source` when the box does not exist.)
- The hook copies no text of the user.
- Anti-goal: the seed must not make the next session's start text longer or noisier, and must not push the hook past its 3000 ms budget per call.

## Approaches considered

- **A. Hook only.** The hook files the plan and shows it. Cost: the sweep counts every open entry, so each session that does not close its plan is listed for 14 days and then named in `expired.log`; "earlier sessions left N open" grows by one per session.
- **B. Hook plus a filter in the binary (chosen).** As A, and the sweep ignores `plan` entries. A plan is session scaffolding: what a session leaves undone becomes a `todo` or `residual` through the end-of-work duty. Cost: an abandoned plan does not reach the next session.
- **C. A new verb `scratch start`.** One call that makes the box, files the plan and prints the demo. Cost: a second surface (IRON LAW 1) for an effect B gets without it.

## Design

**Hook (claude-plugins, `codescout-companion/hooks/session-start.mjs` and `scratch-pointer.mjs`).**
- The seed runs when the binary has `box scratch` and the session's own box does not exist, whatever the `source` (`scratchState` reads `scratch list --all --json`; `exists` is false only when the box holds no entry of any status). A box whose entries are all closed exists, so it is not seeded again. Two calls with the existing 3000 ms limit: `add --kind plan --title "Plan of this session"`, then `list`, each with the session id in the environment (`scratchChildEnv`).
- The injected text shows each command with its real stdout. From `add` it keeps the key line and drops the `note: made the scratch box ... in <path>` line (a long path). From `list` it keeps the entry row and drops the footer.
- Any failure or timeout of either call gives today's prose text, with no seed.
- The text replaces `SCRATCH_SESSION_TEXT`; it does not add to it. It stays at or under 770 B, so the payload pin of 2400 B in `tests/test-session-start-payload.sh` stays. If the demo cannot fit, the builder reports it; the pin is not raised.
- Wording rules (Prompt Hamsa audit): the residual step is bound to "before your final answer"; the entry names its reader ("the next session reads it"); the empty-box duty is dropped; "Files go in the scratchpad dir." and "tell the operator the session can end" are cut.
- Sketch of what the model sees:

```
Scratch box of this session, made by the start hook:
$ codescout box scratch add --kind plan --title "Plan of this session"
2026-12-15-plan-of-this-session
$ codescout box scratch list
2026-12-15-plan-of-this-session  open  Plan of this session
When the task is done: codescout box scratch close <key> done. Before your final answer, file each step you leave undone: codescout box scratch add --kind residual --title T (kinds: note|todo|question|ruling|plan|friction|residual). ...
```

**Binary (codescout, `src/cli/boxes/scratch.rs`, `sweep_one`).**
- The open count and the listed count ignore rows of kind `plan` (the `row.live` filters at the count; `ScratchLine.open` follows).
- A box that is not fresh and whose open entries are all plans is removed with a new `ScratchAction` variant that `scratch_text` prints as nothing (removal lines are not capped today, so one line per session would grow without bound). `--json` keeps the row with `open: 0`.
- At expiry of a box that also holds other open entries, `expired.log` still names every open entry, plans included, so the audit is complete.
- `scratch list` of the session's own box and `scratch list --json` are unchanged: the plan shows there.
- `templates/scratch/readme.md`: the `plan` line says that a plan left open is not shown to later sessions. The USAGE text and the 2026-12-14 spec get a one-line amendment.

## Constraints

- Hook budget: two more 3000 ms calls at worst, on the same path as the existing two.
- Agent-facing text states the current situation only; no history words.
- Release order: install the binary with the filter first, then release the plugin. On a binary of four kinds (before 2026-12-14) `add --kind plan` is refused, so the hook falls back to the prose text and seeds nothing. On a binary of seven kinds without the filter, the seed works but every unclosed plan is listed for 14 days. The CHANGELOG of both repositories says so.
- Every session now makes a box folder under the resident root, outside git; the next root view removes a plan-only box without a line an hour after its last write.

## Verification

- Tests, binary: a plan-only box is removed silently; a plan plus a `todo` lists one open entry; `expired.log` names both; `--json` row has `open: 0` for a plan-only box.
- Tests, hook: seed runs on `startup`, `clear`, `resume` and `compact` when the box does not exist, not when it exists (also not when all its entries are closed) and not in a subagent; failure of `add` or `list` gives the prose text; the text holds the real key; size at most 1300 B; the payload pin holds.
- Behaviour: repeat the 2026-12-15 simulation on task B (one undone step) with the model pinned (sonnet), n=10 per arm, three arms: today's text, the new demo text, and a positive control (a mandatory "before your final answer, file a residual for each undone step"). Prediction: residual filings on B rise from 0 of 3 to at least 6 of 10 with the demo text; if the positive control also stays near 0, the cause is not wording. About 30 runs at 0.2 USD each. Task A is scored on "nothing filed, no `list` call", since its box holds only the plan.

## Left to the builder

The exact words of the text within the byte limit; the name of the new `ScratchAction` variant; how `clear` is detected if the hook has no separate signal (then `startup` only).

## Known limits

An existing session's box has no seeded plan until its session ends; boxes of older binaries are not promoted (2026-12-14 spec). A seeded plan the model never closes is dropped with its box.

## Amendment 2026-12-17

What the built hook does differently from the design above (claude-plugins commits `16497fa9`, `5f993a24`, `dac65eda`; releases 1.27.3 and 1.27.4).

- **Seed on every source.** The operator asked for the box "however the session starts". The gate is the existence of the box, read with `scratch list --all --json`. Plain `list --json` answers `entries: []` both for a missing box and for a box whose entries are all closed, so it cannot tell them apart.
- **Longer text, with a size pin.** The demo text opens with "codescout created a scratch box for you, for your plans, todos, notes, frictions and residuals", states that the box is kept 14 days, and tells the model to finish each entry or hand it to a box with better context (`scratch promote <entry> --to <box>/<collection>`). The text limit in the hook test is 1300 B; the payload pin in `tests/test-session-start-payload.sh` is 2900 B (fixture payload 2674 B).
- **No own collections.** The operator's draft offered own collections for temporary work. The binary refuses them: the key `scratch` is reserved, and `box new … scratch/<name>` fails. The sentence is not in the text.
- **Known imprecision.** "Kept 14 days" is false for an empty box or a box with only open `plan` entries: those go 1 hour after their last change (boxes with closed entries stay 14 days).
- **Wording of the residual directive.** "Each step you leave undone" filed noise on a task with nothing undone (a CHANGELOG line nobody asked for). "Each step of your task that you leave undone" removed it. Measured with `claude -p`, claude-sonnet-5-5, CC 2.1.349, n=10 per arm: task B (a deploy step that cannot succeed) filed a residual in 10/10 runs with both texts; task A (nothing undone) filed in 3/10 runs with the first longer text and 0/10 with the final wording. Plan closed 10/10 in all arms. Limits: one model, experimenter-written tasks, `claude -p` only. Entries: box `prompt-hamsa`, keys `2026-12-16-scratch-start-demo-longer-block-the-residual-directive-holds` and `2026-12-16-scratch-start-demo-each-step-of-your-task-stops-the`.
