---
kind: entry
status: in-force
title: 'Reconnaissance rules kept: a companion fix waits for a version bump, and importance times cost decides explore or ask'
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-14
---

Two rules kept on 2026-12-14 from the memory topic `reconnaissance`, which was archived (the other rules were closed `dropped` in the entry `reconnaissance-promoted-rules-distilled-from-docs-trackers`). The first was re-checked on 2026-12-14: the five profiles still hold a version-keyed cache of `codescout-companion`. The second is an instruction of the operator (2026-08-26).

- **A companion-plugin fix is inert until the version bumps.** All five
  profiles install codescout-companion from a *version-keyed cache*
  (`~/<profile>/plugins/cache/sdd-misc-plugins/codescout-companion/<version>/`),
  so editing `claude-plugins/codescout-companion/` changes nothing any running
  session reads. Verify at the bytes, not at the merge: `grep <the retired
  string> ~/{.claude,.claude-sdd,.claude-kat,.claude-stef,.claude-albert}/plugins/cache/.../hooks/<hook>.mjs`
  — five hits means five stale copies. Closing a companion bug therefore needs
  `plugin.json` bumped + reinstall in all five profiles, and until then
  "merged" and "in effect" are different claims. Measured twice on 2026-08-14:
  the retired "do NOT run index in worktrees" claim still present in all three
  caches after the fix merged to `main`, and the IL3 quoted-pipe false positive
  still firing from the hook while the rebuilt server correctly allowed the same
  command — that disagreement is the tell. (Cache layout re-confirmed 2026-11-27.)

- **Importance × cost decides explore-vs-ask, and cheap+important is never a
  question.** Score what rests on the claim: **high** — it feeds a decision being
  executed *now* (a plan step, a dispatch brief, a gate, an edit about to land);
  **medium** — a later session in this work stream will read it; **low** —
  incidental to this turn. If importance is high and the exploration is cheap
  (one or two tool calls, seconds, no spend, no irreversible side effect),
  **run the exploration.** Do not assert it, do not hedge it, and above all do
  not put it to the user: asking spends a round-trip of their day to buy what
  one call buys, and a question is not a safer form of a guess. Reserve
  questions for what exploration genuinely cannot settle — spend, taste,
  priorities, external facts, or a judgement that is theirs by right. The
  asymmetry that makes this load-bearing: a controller's unverified claim
  becomes a subagent's committed code, and the code outlives the sentence that
  caused it. Promoted 2026-08-26 on user instruction, after one session both
  (a) filed `prompt-surface-measurement-session-log:F-20` for four
  inferred-but-measured-sounding claims in a single task — one of which reached
  a subagent's committed test — and (b) then asked the user whether the
  blast-radius fixture's 4/4/4 bucket mix resembles real codebases, a question
  answerable by two tool calls per symbol against any repo on this machine.
