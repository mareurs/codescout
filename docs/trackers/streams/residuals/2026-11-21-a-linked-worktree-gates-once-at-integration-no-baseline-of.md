---
kind: entry
status: open
title: 'A linked worktree gates once, at integration: no baseline of integration-gate reds exists, so count them before keeping, extending or reverting it'
created: 2026-11-21
direction: box
entry_kind: decision
log:
- '2026-11-21 open created codescout:b6cd198c-8280-4006-a34f-b121939c5779'
source: operator decision 2026-11-21, f7852c214 and ac236872e
status_since: 2026-11-21
---

**Decision, operator 2026-11-21, "for now".** A linked worktree commits on the targeted tests (`scripts/with-slot.sh cargo test`). It runs the full gate once, at integration, on the branch rebased onto the current `experiments` tip, before `git merge --ff-only`. The shared checkout is unchanged. Landed on `experiments`, not pushed: `f7852c214` and `ac236872e`.

**Where the rule is written.** `CLAUDE.md` § Development Commands; `docs/RELEASE.md` § Commit Discipline and § Integrating a Branch into a Moving `experiments` (seven steps, the rebase first); `.codescout/system-prompt.md`; memory `development-commands`. What the decision gives up is in `docs/conventions/gate-ordering.md` § A linked worktree gates once, at integration.

**Reason.** One gate run takes 9 to 11 minutes (`docs/RELEASE.md`).

**What is not known.** No rate of reds at the integration gate was measured before the change. Without it, neither "the change costs more than it saved" nor the opposite can be shown.

**What to count, for each integration after `f7852c214`:**

- the result of the first integration gate, and which lane failed if one did;
- what each red caught: lean lane, long clippy form, workspace member, whole-repo guard, doctest, fmt or Python light lane;
- how many times the tip moved and the gate ran again.

**Instrument and blind spot.** The instrument is the gate output of each integration. Keep the output of the first run: a rerun that replaces it hides the red, and the count is then too low. The five lanes have no count from before the change, so no comparison with the old rule is possible. The only comparison is with the cost of 9 to 11 minutes per commit.

**Not yet tested.** The seven integration steps are written, not exercised. The first integration under them also tests the loop where the tip moves between the gate and the merge.

**Revisit.** Decide to keep, extend or revert after ten counted integrations or after 30 days, whichever comes first. The number ten is a guess, not a measurement. The collection marks an open entry stale after 30 days.
