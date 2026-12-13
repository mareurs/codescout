---
kind: entry
status: in-force
title: Gate speed measurements (2026-11-01)
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

**Moved from the topic `research/gate-speed-20261101` on 2026-12-14.**

Question: what in `./scripts/gate.sh` is slow or redundant? Machine "ripper", 64 cores, peers running (load median 11-44 during runs). Tree: working tree at HEAD e8b9935c4 plus peers' uncommitted edits. Raw files: session scratchpad gate-measure/ (gone with the session).

## Parts

- [[gate-speed-measurements-2026-11-01-where-the-gate-time-goes]] Gate speed measurements (2026-11-01): Where the gate time goes (full gate, experiments e090efdfb, heavy load)
- [[gate-speed-measurements-2026-11-01-libtest-vs-nextest-on-the]] Gate speed measurements (2026-11-01): libtest vs nextest on the same lib binary (default features)
- [[gate-speed-measurements-2026-11-01-the-12-s-tests-tools]] Gate speed measurements (2026-11-01): The 12 s tests (tools::config::tests::projectstatus*, ~26 tests >= 15 s under nextest)
- [[gate-speed-measurements-2026-11-01-lean-vs-default-lane]] Gate speed measurements (2026-11-01): Lean vs default lane overlap (nextest test lists)
- [[gate-speed-measurements-2026-11-01-other-facts]] Gate speed measurements (2026-11-01): Other facts
- [[gate-speed-measurements-2026-11-01-result-the-real-gate-on]] Gate speed measurements (2026-11-01): RESULT: the real gate on nextest (2026-11-01, branch feat/gate-nextest-20261101 at a1d7ca6c5 before two rebases; MERGED fast-forward into experiments at d510270e4 on 2026-11-01, NOT pushed; the merged-result gate on 9e6920f1f gave TOTAL=497 PYTHON=144 FMT=4 CLIPPY=70 LEAN=105 DEFAULT=174, lean 5960/5960 and default 8797/8797, all exits 0; the second rebase added one docs-only peer commit and was checked with issueclusters/resultcaps/committedpaths/doctool_refs, 147/147, not a full gate; ./scripts/gate.sh --check in the worktree)
