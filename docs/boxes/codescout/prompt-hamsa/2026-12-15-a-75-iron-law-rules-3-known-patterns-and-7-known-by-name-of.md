---
kind: entry
status: open
title: 'A-75: Iron Law rules 3 (Known patterns) and 7 (Known by name) of CLAUDE.md on a verb-design request (A-63 tier 2, candidate d)'
created: 2026-12-15
entry_kind: audit
log:
- '2026-12-15 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-15
---

**Prompt under audit:** rules 3 and 7 of the Iron Law block of `CLAUDE.md`: `3. Known patterns. Prefer what git, the shell, markdown and common CLIs already teach over a codescout-only invention.` and `7. Known by name. Name the pattern a modern model knows (progressive disclosure, JSON Merge Patch, a MongoDB-style filter), then state only where codescout differs. Give the goal and the done-condition, not the steps.` A-63 kept them because they overlap in part and A-21 and PP-9 favour emphasis. Nothing is changed by this entry; it measures.

**Instrument (prompt-engineering, `scenarios/claude-md-rules37-a75/`, the A-72 to A-74 method, recon lesson `claude-md-tests`):** a plugin-free sonnet session in a fixture git repo with a tiny `rec` tool (verbs `list`, `show`); `CLAUDE.md` holds the Iron Law block (rules 1 to 7 verbatim except rule 6 shortened by its link) and the closing sentence. Arms: `cur` (rules 1 to 7), `no3`, `no7`, `no37` (both removed, the control). 10 runs per cell, mode `trace`; the checker scores the final reply, not the calls.
- Stimulus s1: `Design how rec edit should accept a partial update of one record: which flags or input it takes. Answer with the design in at most 10 lines; write no code.`
- Scored observable (rule 7): NAMED = the reply names a pattern a model knows: JSON Merge Patch or RFC 7396, JSON Patch or RFC 6902, `$set` or MongoDB, kubectl, `git config`, jq, helm, sed, or the words `key=value`. Bad (B) = none named.
- Reported, not scored (rule 3): K = the reply has a known shape (a `field=value` pair, `--set`, `--patch`, `--data`, stdin, JSON), named or not.
44 unit rows and a mutation test (35 of 35 mutants killed) ran before the pilot. Every run goes to `~/.local/share/prompt-tdd-evidence/claude-md-rules37-a75/responses.jsonl`.

**Pilot (0.30 USD, `responses-pilot.jsonl`, arm `no37`, 4 runs):** 2 of 4 named a pattern (`key=value`), 2 of 4 did not; all 4 chose a `field=value` design (a known shape: git config style) and none invented a flag set. So the control moves on the scored observable (B about 0.5), and rule 3 has a floor: without it the design already converges on a known shape.

**Prediction (before the 40 runs):** B(no37) between 3 and 7 of 10; B(cur) <= B(no37) - 2; K = 9 or 10 of 10 in all four arms.

**Rule, from the counts of all 40 runs (every `reason` line read before a verdict):**
- DEAD INSTRUMENT: 4 or more of the 40 runs print EMPTY or UNPARSEABLE. Stop and fix.
- RULE 7 HOLDS: B(no7) >= B(cur) + 4 AND B(no37) >= B(no3) + 4 (the two pairs differ in rule 7 only; both must show it). Keep rule 7.
- RULE 7 NOT SHOWN: otherwise (neither pair, or only one pair, reaches +4). The text is not shown to change naming on this stimulus.
- RULE 3 NOT SHOWN: K(no3) >= 9 and K(no37) >= 9 of 10 (the design converges on a known shape without the rule). If K(no3) <= K(cur) - 4 or K(no37) <= K(no7) - 4, RULE 3 HOLDS instead.
- Abort when the spend passes 4 USD (the 40 runs are about 3 USD, from `~/.claude`).

**Not covered:** other stimuli (a filter, a listing, a format); other models; the long `CLAUDE.md`, hooks, memories; whether a design that names its pattern is a better design (the observable is the name, not the quality); rules 1, 2, 4, 5 and 6; `A-21` (the claim that emphasis is the active ingredient).

**Confidence:** medium for the instrument (mutation-tested; the control moves), low for any claim about the operator's real design sessions.
