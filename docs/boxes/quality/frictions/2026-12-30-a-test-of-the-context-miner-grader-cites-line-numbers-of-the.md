---
kind: entry
status: inbox
title: A test of the context-miner grader cites line numbers of the live src/tools/grep.rs, so an edit of that file turns the gate red
created: 2026-12-30
entry_kind: friction
log:
- '2026-12-30 inbox created codescout:277c7017-e194-4264-aba3-01acaa359b8c'
severity: low
status_since: 2026-12-30
---

**What happened:** the full gate of 2026-12-30 was red on `tests/test_context_miner_eval_harness.py::test_grader_passes_its_controls`. `scripts/evals/context-miner/controls.json` cites `src/tools/grep.rs` by line for two controls, and those lines had moved. It is a repeat: `0258a2f00`, `1986190b9` and `c04c5097f` all only moved a cited line. No targeted test of a change in `grep.rs` names this file, so the red shows first at a release gate.

**Wanted:** the controls cite a file that does not move, for example a small fixture next to `controls.json`, and not live source or a live box entry.
