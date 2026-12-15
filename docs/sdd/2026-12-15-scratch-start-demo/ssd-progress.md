# SDD ledger — plan: docs/superpowers/plans/2026-12-15-scratch-start-demo.md

Spec: docs/superpowers/specs/2026-12-15-scratch-start-demo-design.md (approved 2026-12-15, approach B). Operator (Broca) approved the plan and execution method (subagent-driven) 2026-12-15.
Branches: codescout `feat/scratch-start-demo` (worktree `.worktrees/scratch-demo`, base ed33e80b8); claude-plugins `feat/scratch-start-demo-text` (worktree `/home/marius/work/claude/claude-plugins-scratch-demo`, base fa5ad12a of `main`).
No push, no release, no merge without the operator's word.

## Pre-flight scan (2026-12-15)

| Row | Check | Finding |
|---|---|---|
| T1 vs T2 | share a file or interface? | No file. T2 consumes only the stdout of `scratch add` and `scratch list`; T1 changes neither (`add` prints the key, `list` prints rows and footer). Clean. |
| T1 vs T3, T2 vs T3 | T3 consumes T1 binary and T2 plugin folder | T3 runs after both reviews. Clean. |
| T1 own text | tests vs code vs files | Test names and helper `E::add_kind` do not exist yet: T1 Step 1 creates it. `entry_kind` on `row.node.meta` exists (read at scratch.rs expiry code). `tests/cli_box_scratch.rs` exists. The readme test in `templates.rs` is named loosely: implementer finds it. Clean. |
| T2 own text | tests vs code vs files | `scratchSeedDue`, `scratchSeed`, `scratchDemoText`, `codescoutText` are all defined in T2 Interfaces. `scripts/check-versions.sh` is at the plugins repo root (plan writes it relative to the root). `miner-guidance` may be red in a linked worktree (plan notes it). Clean. |
| T3 own text | files | Harness in the session scratchpad, no git. Main `claude-plugins` is at fa5ad12a, not bb8e854c (moved); arm `old` uses current `main`. |

Rulings:
- Ruling: arm `old` of T3 uses claude-plugins `main` at fa5ad12a, not bb8e854c — main moved and still carries the same scratch text (verify at T3) — costs a repeat of the arm if the text differs.

## Task log
- Task 1: dispatched to implementer a4ec5168f658283b9 (sonnet), BASE ed33e80b83049b648642681cbcbd3082def50c45. Task 2 brief written (task-2-brief.md); Task 2 is dispatched after Task 1 review (never parallel implementers).
- Task 1: implementer DONE_WITH_CONCERNS, commit 66c6d18cc (gate rc=0). Opus reviewer a875491aaa5e0b1a9 dispatched on review-ed33e80b8..66c6d18cc.diff.
- Ruling: plan-only box older than 14 days is removed silently, no expired.log line — spec says a plan-only box is removed without a line and names expired.log only for boxes with other open entries — costs: an abandoned plan older than 14 days leaves no audit line (accepted by spec Known limits).
- Task 1: review (opus) Spec ❌ / Needs fixes: Important 1 = spec asks a one-line USAGE amendment (scratch.rs:81-90), plan Step 4 dropped it (verified: USAGE unchanged). Fix round 1 dispatched to the implementer.
- Task 1: minor (deferred): no test for a 15-day plan-only box (scratch.rs:1638-1648)
- Task 1: minor (deferred): readme general sentence 'expiry names each open entry in expired.log' is not exact for plan-only boxes (readme.md:25)
- Task 1: minor (deferred): report_and_expire doc says 'open plan entries beside terminal ones'; code also removes plans-only; doc lines past 100 columns (scratch.rs:1229-1234)
- Task 1: minor (deferred): expired row shows open:1 beside dropped:2 in JSON; one-line note on ScratchLine.open (scratch.rs:1684-1690)
- CARRY TO TASK 2 DISPATCH: scratchSubagentLine(scratchOpenCount(...)) counts the own box, plans included, so after the seed every subagent of a seeded session would get the 'Before anything else, run codescout box scratch list ... 1 open entry' line. Spec anti-goal: the seed must not add noise. Task 2 must not let the seeded plan trigger that line (either count non-plan entries only for the subagent line, or skip the line when the only open entry is the seed).
- Task 1: fix round 1/5 (1 addressed, 0 open; commits 66c6d18..50e7f5503). Task 1: complete (commits ed33e80..50e7f5503, review clean, 4 minors deferred).
- Ruling (Task 2): scratchOpenCount in scratch-pointer.mjs counts only entries whose JSON kind is not 'plan' (verified: subagent-guidance.mjs:202 feeds it to scratchSubagentLine; session-start feeds the resume text) — the seeded plan then adds no line to subagents or to a resume, and scratchSeedDue(count,source) keeps its plan signature with count===0 meaning 'no entry other than a plan' — costs: a resume of a session whose only entry is its plan gets the prose text, not a count line; a repeat seed on a reused session id is refused by add and falls back to prose.
- Task 2: dispatched (sonnet), BASE fa5ad12a2486f0f6389c4d84b1f8304cdf665d62, worktree claude-plugins-scratch-demo.
- Task 2: implementer DONE_WITH_CONCERNS, commit 2b21de09 (demo 737 B, fallback 628 B, payload 2363 B). Concern: run-all red only for env reasons (ws missing, miner-guidance, background-wake-package). Concern: old binary prints the note line on stdout. Opus reviewer dispatched.
- Task 2: review (opus) Spec ✅ / Approved, no Critical or Important. Task 2: complete (commits fa5ad12a..2b21de09, review clean, 5 minors deferred).
- Task 2: minor (deferred): scratchSeed takes the first list row, not the row of key; a startup/clear that reuses a session id (box holds only a plan, count 0) files a second plan and the demo shows the wrong row; fix: take the line starting with `${key} ` else null; also check key matches /^[a-z0-9-]+$/ (scratch-pointer.mjs:58)
- Task 2: minor (deferred): no test for a list timeout (list-slow) (scratch-pointer.test.mjs:215)
- Task 2: minor (deferred): demo states promotion without 'an hour after the last write, if a target exists' (scratch-pointer.mjs:69); ~20 B, fits 770 B
- Task 2: minor (deferred): subagent line and resume count line say the count includes plans, but scratchOpenCount leaves plans out (scratch-pointer.mjs:98,108): wording
- Task 2: minor (deferred): no runtime cap on key/row size in the demo (optional)
- Cannot-verify (Task 2): does Claude Code keep session_id across /clear; does a Codex subagent thread fire SessionStart with source startup (would seed its own box). Check in final review / measurement.
- Final review (opus, both repos): Needs fixes. Important F1 (verified at liveness.rs:38 and scratch.rs:1639): Codex ids are liveness Unknown, so a live Codex thread's plan-only box is removed silently 1 h after its last write. Important F2: readme.md:25 says a box with no open entry goes 1 h; plan-only boxes also go after 1 h with no line. Fix wave (one subagent): F1, F2, plus T1-1 test (old plan-only box) and T1-3 doc wording folded in.
- Ruling: the final-review fix wave covers codescout only (F1, F2, T1-1, T1-3); plugin minors T2-1..T2-5 and vacuous-test minor (seed_is_null_when_list_fails guards) stay deferred — the reviewer judged them safe to leave; T2-1 is reachable only when a session id is reused at startup/clear, and /clear is believed to mint a new id (unverified) — costs: a second plan and a wrong demo row in that rare case.
- CORRECTION to ledger: the earlier ruling said a repeat seed is refused by add; false, write_free suffixes -2 (scratch.rs:580-601). The brief's premise 'note goes to stderr' is false: with_notes appends it to stdout after the key (read.rs:67-90); the hook keeps the first non-empty line, so it holds.
- Final review minors: scratch.rs:512 ensure() makes the box before the kind check (4-kind binary leaves an empty box if release order breaks); closed plan leaves an all-terminal box and the next text root view prints one 'removed' line (bounded); payload Test 1 seeds a real box in the real resident root if XDG_CACHE_HOME/CODESCOUT_RESIDENT_ROOT is set; release: install the binary (./scripts/rb.sh) before merging the plugin branch.
- Fix wave (final review): commit 3d7b8a862, gate rc=0. Implementer concern: a Claude session unknown to the registry is also Unknown, so its plan-only box stays 14 days (no line, folder lingers); e2e test now ages boxes 15 days. Scoped re-review dispatched. Ruling: accept lingering plan-only folders of unregistered sessions for 14 days — spec goal 3 (no line, no count) holds; cost: disk clutter of one small folder per such session, bounded by the 14-day TTL.
- Fix wave re-review (sonnet): All findings addressed, no new Critical/Important. Task 1 final: commits ed33e80..3d7b8a862. Task 2 final: fa5ad12a..2b21de09. Both whole-branch reviews clean. Minor (deferred): no test places an Unknown box at exactly the 14-day boundary; e2e test name says 'dead session' but its fixture is Unknown; readme/CHANGELOG name only the Codex case while code keys on != Dead; sessions unknown to the registry keep plan-only folders 14 days.
- Next: Task 3 (measurement, controller): build binary from branch tip 3d7b8a862, run 3 arms x n=10 on task B with --plugin-dir; then finishing-a-development-branch (merge needs operator word).
- Task 3 (measurement) done: old 0/10, demo 3/10, control 10/10 (prediction was >=6/10 for demo). Recorded in the root ledger (key 2026-12-15-scratch-start-demo-measured-residual-filed-in-3-of-10) and the Hamsa audit closed as partial.
