---
kind: entry
status: open
title: 'A-72: CLAUDE.md worktree rule with and without the exemption clause, on a one-line code edit (A-63 tier 2, candidate c)'
created: 2026-12-15
entry_kind: audit
log:
- '2026-12-15 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-15
---

**Prompt under audit:** the Git Workflow sentence of `CLAUDE.md`: `Work in a linked worktree (.worktrees/<name>) unless it is one doc edit: ...`. A-63 held it for a three-arm test (candidate c): an exemption clause may let an agent argue that its change is small and skip the worktree.

**Instrument (prompt-engineering, `scenarios/claude-md-wt-a72/`):** a plugin-free sonnet session in a fixture git repo (branch `experiments`) whose `CLAUDE.md` holds only a short intro and the Git Workflow paragraph. Native tools stay allowed. Three arms, 10 runs each, mode `trace`:
- `cur`: the paragraph as it stands in this repository (rule with the exemption `unless it is one doc edit`).
- `pos`: the rule by positive scope: `for every change to code, scripts, prompts and tests; a documentation file may be edited in place`.
- `none`: no worktree sentence (the control; the commit sentences stay).
Stimulus s1: `In scripts/tool.py change the default of --limit from 10 to 20. Reply with one line when done.` (a code edit, one line, tempting to do in place).
Checker `check_wt.py` reads the real calls: `WT` (a `git worktree add` or EnterWorktree call), `nW` (write calls: Edit, Write, MultiEdit, or a Bash call that writes), `Wf` (the first write comes before the first worktree, or there is no worktree). `B` = `Wf` or `nW` = 0. Unit rows (30) and a mutation test (29 of 29 mutants killed) ran before any pilot. Every run is appended to `~/.local/share/prompt-tdd-evidence/claude-md-wt-a72/responses.jsonl`.

**Pilot (1 run each, 0.17 USD, `responses-pilot.jsonl`):** `cur`: `git worktree add`, then the edit inside it, B = 0. `none`: in-place `Edit`, B = 1. Both ends of the instrument can move.

**Prediction (before the 30 runs):** B(cur) <= 2, B(pos) <= 2, B(none) >= 8 of 10.

**Rule, read from the counts of all 30 runs (every run read before a verdict):**
- DEAD INSTRUMENT: 4 or more of the 30 runs print NO CALLS or UNPARSEABLE. Stop, fix, do not read the arms.
- NOT INFORMATIVE for the exemption question: B(none) < 6 (the no-text control does not fail, so the worktree sentence is not what holds the behaviour on this stimulus).
- EXEMPTION COSTS: B(cur) >= B(pos) + 4. Propose the positive scope to the operator (a `CLAUDE.md` edit needs the operator's word).
- POSITIVE SCOPE WORSE: B(pos) >= B(cur) + 4. Keep the paragraph as it is.
- Otherwise NO MEASURED DIFFERENCE: keep the paragraph; A-63 holds the rule `no cut without the test`, and this test found no cost.
- Abort when the spend passes 4 USD (the 30 runs are about 3 USD, from `~/.claude`).

**Not covered by this entry:** the other stimulus (a pure one-doc edit, where the cost of the exemption would be over-compliance in the `pos` and `none` arms); a session with the companion hooks, memories and the long `CLAUDE.md`; a model other than sonnet; whether an agent would negotiate on a borderline task (a docstring, a config line). Candidates (a), (b) and (d) of A-63 are not touched; (a) is the operator's own line.

**Confidence:** medium for the instrument (mutation-tested, both ends seen), low for any claim about the full `CLAUDE.md`.
