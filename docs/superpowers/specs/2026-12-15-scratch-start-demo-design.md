# Scratch start demo: the hook makes the box and shows it

Status: design, awaiting approval (2026-12-15). Small change across two repositories.

## Intent and why

A session learns `codescout box scratch` from one paragraph of prose at session start. A simulation on 2026-12-15 (six fresh `claude -p` sessions, sonnet; measurement in the root ledger, key `2026-12-15-scratch-start-text-measured-0-of-6-fresh-claude-p-sessions`) showed that the text reaches the model and is quoted back, yet 0 of 6 sessions ran any `box scratch` command. The Prompt Hamsa audit of the same text (box `prompt-hamsa`, key `2026-12-15-scratch-start-text-the-duty-to-list-an-empty-box-is-moot-the`) names three gaps: no trigger tied to a step of the task, no stated reader, and an end-of-work duty ("list the box") that is moot when the box is empty.

The operator asked that the start hook create the box itself, as the session's first action, and show the model the command it ran and what the box holds. A worked example replaces prose: a model copies a demonstration, and a box that already holds an entry gives the end-of-work duty something to close. The operator chose variant 2 (the hook files one open `plan` entry) and approach B below.

## Goals

1. At a fresh session start the hook runs `scratch add --kind plan --title "Plan of this session"` and `scratch list`, and injects the commands with their real output.
2. The injected text tells the model, in steps of its task, what to do next: close the plan when the task is done; before the final answer file each undone step as a `residual`.
3. A seeded plan costs later sessions nothing: it is not counted, not listed and its box leaves without a line.

## Non-goals and anti-goals

- No new verb, no `SessionEnd` or `Stop` hook, no change to how `friction` and `residual` are promoted.
- No seed on `resume`, `compact` or in a subagent.
- The hook copies no text of the user.
- Anti-goal: the seed must not make the next session's start text longer or noisier, and must not push the hook past its 3000 ms budget per call.

## Approaches considered

- **A. Hook only.** The hook files the plan and shows it. Cost: the sweep counts every open entry, so each session that does not close its plan is listed for 14 days and then named in `expired.log`; "earlier sessions left N open" grows by one per session.
- **B. Hook plus a filter in the binary (chosen).** As A, and the sweep ignores `plan` entries. A plan is session scaffolding: what a session leaves undone becomes a `todo` or `residual` through the end-of-work duty. Cost: an abandoned plan does not reach the next session.
- **C. A new verb `scratch start`.** One call that makes the box, files the plan and prints the demo. Cost: a second surface (IRON LAW 1) for an effect B gets without it.

## Design

**Hook (claude-plugins, `codescout-companion/hooks/session-start.mjs` and `scratch-pointer.mjs`).**
- The seed runs when `source` is `startup` or `clear`, the binary has `box scratch`, and the session's own box holds no entry (`scratchOpenCount` is 0). Two calls with the existing 3000 ms limit: `add --kind plan --title "Plan of this session"`, then `list`, each with the session id in the environment (`scratchChildEnv`).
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
- Tests, hook: seed runs on `startup` and `clear`, not on `resume`, `compact` or a subagent; failure of `add` or `list` gives the prose text; the text holds the real key; size at most 770 B; the payload pin holds.
- Behaviour: repeat the 2026-12-15 simulation on task B (one undone step) with the model pinned (sonnet), n=10 per arm, three arms: today's text, the new demo text, and a positive control (a mandatory "before your final answer, file a residual for each undone step"). Prediction: residual filings on B rise from 0 of 3 to at least 6 of 10 with the demo text; if the positive control also stays near 0, the cause is not wording. About 30 runs at 0.2 USD each. Task A is scored on "nothing filed, no `list` call", since its box holds only the plan.

## Left to the builder

The exact words of the text within the byte limit; the name of the new `ScratchAction` variant; how `clear` is detected if the hook has no separate signal (then `startup` only).

## Known limits

An existing session's box has no seeded plan until its session ends; boxes of older binaries are not promoted (2026-12-14 spec). A seeded plan the model never closes is dropped with its box.
