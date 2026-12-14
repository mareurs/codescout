---
kind: entry
status: open
title: 'native-delivery Phase 2 Release A: rulings and deferred minors from the SDD run'
created: 2026-12-14
entry_kind: note
log:
- '2026-12-14 open created codescout:75840d0b-294c-4395-8871-c0310db04460'
status_since: 2026-12-14
topics:
- native-delivery
---

Release A of Phase 2 is merged into claude-plugins main (c87cfa04..c9176122, 12 commits, no release, no push). Spec docs/superpowers/specs/2026-12-14-native-tools-deliver-the-box-phase-2-design.md, plan docs/superpowers/plans/2026-12-14-native-tools-deliver-the-box-phase-2-release-a.md. The SDD workspace is deleted; this entry is the durable copy.

**Rulings (with cost if wrong).** (1) Two small Task 1 test cases went to the Task 2 implementer, one extra commit. (2) agy-bridge sets TOOLS_LISTED too, so detectFactsForAgy forces NATIVE_TOOLS false: one line. (3) Three Task 2 minors went to Task 3 as a chore commit. (4) Handlers, describe advice and guard read the key from one resolved folder (callCwd: the agent cwd when the host reports it, else the session cwd), because the key file is git-ignored here and a worktree has no copy: one helper. (5) A final fix wave: README clause and a detectFacts value-table test (a mutation accepting 1 had survived). (6) A pre-tool-guard.test.sh case for Codex with native_tools true is deferred: indirect cover exists.

**Deferred minors.** nativeToolsOn and detectFacts differ on CS_COMPANION_IGNORE_PROJECT_CONFIG and on an unreadable first file (blockReadsOff shares both). $.agent.list() is called up to 3 times per subagent Read/Write/Edit (perf only). agent-hooks.mjs:141 still says not native Read/Grep/Bash on source (an instruction, revisit in Release B). The true/"true" rule exists in pin.mjs and inline in lib-core.mjs. The describe text follows the session folder, so a worktree subagent whose folder lacks the key may see no pointer for native Read/Edit/Write (named in the README row).

**Open for the operator.** Which gate-2 rule governs (80% rule cd26f6f20 or the +15-point use-lift amendment of 2026-12-08); which repository root the S2 ruling reads. Before the first opt-in: read p50 and p95 of latency_ms of the native: rows after one working day (threshold about 150 ms).

**Release B (stub, not planned).** After the S2 ruling read is recorded (2026-12-22 16:00 UTC at the earliest): flip the default of native_tools, add native:Edit and native:Write to the EDIT set of s2_live_measure.py, remove the key.
