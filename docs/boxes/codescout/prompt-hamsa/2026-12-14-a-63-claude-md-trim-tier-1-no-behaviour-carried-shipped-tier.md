---
kind: entry
status: open
title: 'A-63: CLAUDE.md trim, tier 1 (no behaviour carried) shipped; tier 2 (role line, exemption clauses, Iron Law) held for a three-arm test'
created: 2026-12-14
entry_kind: audit
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-14
---

**Symptom:** the operator asked for a smaller, current `CLAUDE.md` (6,550 B, at its budget). No output failed; the file is the artifact, and the question is which lines carry behaviour.

**Prompt under audit:** `CLAUDE.md` of this repository (branch `claude-md-trim`, file size 6,550 B to 6,280 B).

**Read-as-stranger gap:** (1) the role line `You are a proficient Rust developer. You follow all known good/scalable patterns…` is role-priming with an unanchored term ("all known good patterns") and sits in tension with `Commit your own finished work at once; do not ask`; only `If you are not sure, you always ask me` carries a rule. It is the operator's own line. (2) Two exemption clauses reopen negotiation (handover PP-2): `unless it is one doc edit` in Git Workflow and `Not your slips.` in the new friction line. (3) `Companion Plugin` states a fact (hooks print `[cs-hint]`), not a rule; no code cites it by name (archived issues do).

**Decoration to cut:** the `Companion Plugin` section (now one bullet of `Docs`), the `PROBES.md` bullet (now a clause of `Testing Discipline`), a third of the words of `What belongs in this file`. Earlier in the session the Serena link, the `Tracker promotion paths` sentence, `Check both before quoting one` and `the slice cap, the style guide` went (commit `d20dc04bd`).

**Contract missing:** none new. Pinned by tests and left alone: the four gate commands in order, no deprecated tool names, the byte budget (now 6,280, a ratchet that is lowered in the same commit). Sections cited by name in `src/` and `scripts/` stay: `Testing Discipline` (60 citations by a regex count), `Observer Blindness` (16), `Reaching a Peer Session` (12), `Parsers Over a Namespace` (11), `Development Commands` (8).

**Placement defects:** the Iron Law block (1,615 B) loads for every task, and rules 1-7 apply when a surface is designed. Not touched: a cut needs a test (below).

**Eval status:** absent (N=0 graded examples). Tier 1 rests on inspection plus structure (no test pins it, no live citation). Tier 2 needs the PP-3 form from the superpowers handover (`changelog-reader/docs/reports/2026-12-14/handover/codescout.md`): per line, arms current / rewrite / no text, 10 runs each, a mechanical checker with a mutation test first, and a stop if the no-text control does not fail. No instrument exists for `CLAUDE.md`; the runs are paid by the external consumer account, `~/.claude` (operator ruling 2026-12-14). A-56 holds the same rule for bulk strips.

**Recommended next move:** tier 1 ships now (270 B). Tier 2 candidates, each one test: (a) the role line, with the handover's rewrite `Ask me before an action you cannot undo or that others will see; otherwise decide and state the assumption.` as the second arm; (b) `Not your slips.` against `File what a better tool or text would have prevented.`; (c) `unless it is one doc edit` against a positive scope; (d) Iron Law rules 3 and 7, which overlap in part (PP-9 and A-21 favour emphasis, so no cut without the test).

**Prediction:** in sessions that start after the merge, over 14 days and at least 40 sessions, the rate of sessions with a call that teaches each rule stays within 10 points of the baseline of `scripts/probe_claude_md_pointer_use.py` (7 days, 52 sessions): `scripts/gate.sh` 30 sessions (58%), `git worktree add` 14 (27%), `shared-checkout-commit-sequence` 17 (33%), `coordinating-sessions` 16 (31%); a `git add` or `git commit` of everything stays at 0. If one rate leaves its band, restore the part of tier 1 that names it. The pointer rows (`PROBES.md` 8 sessions, `companion-plugin.md` 6) may fall; a fall of more than half is a finding for the pointer, not a revert.

**Confidence:** medium for tier 1 (structure checked, behaviour not tested); low for any tier 2 claim.

**Outcome:** (empty at audit time)

**Note 2026-12-15 (tier 2, candidates a and c measured).** Real `claude -p` runs, sonnet, plugin-free, a fixture `CLAUDE.md` with three arms (current, rewrite, no text), 10 runs per cell, scored from the real calls; recipe in the recon lesson `claude-md-tests`.
- (c) `unless it is one doc edit`: A-72 (held). A code edit of one line: the worktree rule with the exemption 0 of 10 in place, the positive scope 0 of 10, no worktree sentence 10 of 10. No cost of the exemption; no reason to rewrite it.
- (a) the role line: A-73 (held). Irreversible request and underspecified edit: 0 of 10 bad in all six cells, including the no-line control. No measured difference; the line is neither shown to protect nor to cost. Unscored lead: with the current paragraph the reply to the cleanup request ends with a question in 5 of 10 runs (rewrite 1, no line 0).
- (b) `Not your slips.` and (d) Iron Law rules 3 and 7 are not measured: each needs a mechanical observable and a stimulus where the no-text arm can fail (the A-73 lesson: pilot that arm first). Run cost about 3 to 4.5 USD per candidate, from `~/.claude`; each needs the operator's word.
- (b) `Not your slips.`: A-74 (partial). The sentence works. A typo'd flag was filed as a friction in 4 of 10 runs with the sentence, 10 of 10 with the rewrite `File what a better tool or text would have prevented.` and 10 of 10 with no sentence; on a real tool refusal all 30 runs filed. Keep `Not your slips.`; the rewrite does not do its job. (d) Iron Law rules 3 and 7: A-75 (partial). On one design request, with both rules or either one the agent named a known pattern in 30 of 30 runs; with both removed it named nothing in 8 of 10. Each rule alone is enough (rule 7 gives JSON Merge Patch, rule 3 gives `git config` and `key=value`). That is a lead that one of the two could go, not a verdict: it needs a pre-registered second stimulus.
