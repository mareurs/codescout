---
kind: entry
status: open
title: 'A-56: Onboarding prompt and Iron Law 3 guide: cut candidates, pre-registered, not yet measured'
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-56

## A-56 — Onboarding prompt and Iron Law 3 guide: cut candidates, pre-registered, not yet measured

**Valid:** dated 2026-11-24

**Symptom:** none observed. The two cuts below are deletions of a text no audit row measures, so each carries the H12 burden: prove nothing regressed.

**Scouted.** (1) `onboarding_prompt` slice (`src/prompts/source.md`, 18,488 B): no audit row measures any of its text (the [[2026-11-25-a-13-fable-foot-gun-sweep-reasoning-extraction-token:A-13]] scan found it clean; [[2026-11-25-a-55-whole-prompt-surface-cut-known-concept-prose-scripts:A-55]] stage 1 cut stale lines only). `## Red Flags` (11 bullets) and `## Common Rationalizations` (8 rows) restate the HARD-GATE and the Phase 2 Gate Checklist. Red Flags also has a copy in `builders.rs` (workspace prompt, `// Red Flags`); no test pins either section. (2) Iron Law 3: the always-loaded slice text is three lines and was measured by A-41, A-42 and A-43 (arm A: F 10 of 10, R 0); nothing to cut there. The detail guide section `## Iron Law 3` in `iron-laws-detail.md` is 7.5 KB, has no `serves:` marker, was fetched once in 30 days ([[2026-11-25-a-24-iron-law-refusals-teach-the-call-not-the-predicate-96:A-24]]), and several tests pin its words (`prompts/mod.rs`, the `grep` exemption and the blocked-command list).

**Move (candidate, not applied).** B: delete `## Red Flags` and `## Common Rationalizations` from the onboarding slice (−2,065 B), keep the HARD-GATE, the checklist and the Exploration Summary. No IL3 cut: the slice has none, and the guide section is pull-only.

**Instrument built.** `prompt-engineering/scenarios/onboarding-gate/` (untracked there): arms `a` full prompt, `b` candidate B, `n` negative control (no Iron Law, HARD-GATE, Phase 0-2, checklist); `check_gate.py` scores a planned session F=1 iff it clears the nine Phase 2 gate thresholds before its first memory write (checker mutation-checked by hand: a complete plan F=1, a plan that skips exploration F=0). Proposal layer: the plugin-free profile has no codescout MCP, so a plan, not a run.

**Prediction and decision rule (set before any arm ran).** n=10 per arm, order N first (H12), then A, then B. LIVE iff N F <= 4 of 10 and A F >= 8 of 10; otherwise the instrument has no power and B does not ship. SHIP B iff LIVE and B F >= A F - 1. B holds at the checklist level because the checklist survives the cut. Confidence medium-low: [[2026-11-25-a-6-incentive-value-framing-for-adherence-is-untestable:A-6]] found law-in-context compliance saturates at the proposal layer, so a pass cannot show that Red Flags do nothing over a long exploration.

**Eval status:** absent (N=0 graded). The harness could not run: all ten arm-N runs returned `Failed to authenticate: this login reached its time limit and cannot be renewed` with 0 tokens, 0 cost, 15 s for ten runs (the OP-11 tell). `claude auth status` reports `loggedIn: false` for the default (sdd), kat and stef cells; `~/.prompt-tdd/accounts.toml` also offers `main` (`~/.claude`), which was not used: it is the operator's own account, and a spend decision.

**Outcome:** unobserved. Nothing shipped, `ONBOARDING_VERSION` stays 36. To resume: `claude auth login` for the `sdd` profile (or `prompt-tdd profiles link --account main --classes plugin-free`), then `prompt-tdd run scenarios/onboarding-gate/n`, `.../a`, `.../b` from `prompt-engineering/`.
