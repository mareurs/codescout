---
kind: entry
status: done
title: A whole-branch Opus review that ran git experiments in a throwaway repo found the commit-path hazards that three green gates and nine task reviews hid
closed: 2026-11-18
created: 2026-11-18
entry_kind: win
status_since: 2026-11-18
archived: 2026-12-01
---

## W-9 — A whole-branch Opus review that ran git experiments in a throwaway repo found the commit-path hazards that three green gates and nine task reviews hid

**Valid:** dated 2026-11-18

**Pattern:** the box command's commit path (a private git index, a pinned base, a compare-and-swap undo) was reviewed per task, then once for the whole branch by an Opus reviewer who was told to re-derive the safety invariants and to prove each with an experiment in a throwaway repository, not by reading. The scoped re-reviews of the two fix waves got the same instruction and a table to fill: for each outcome of the commit function, what HEAD, the shared index and the working tree hold.

**Found (all fixed before the merge unless noted):** a lookup of our own commit by tree and subject could name a peer's commit or print a false "not among the last 50" (fixed by a nonce trailer); the undo's compare-and-swap had no test (an unconditional `update-ref` passed every test); a peer commit landing between `read-tree HEAD` and `git commit` was reverted on the tip with exit 0 (reproduced; fixed by a pinned base and a parent check); every outcome where the commit stands but a later step failed printed `not committed`, which tells a session to re-run the verb and file duplicates; and, found only by the second re-review, those same outcomes returned before the shared-index update, so the entry showed as a staged deletion and a peer's next plain `git commit` recorded the deletion (reproduced). One residual window of milliseconds (N-4) was accepted by the operator.

**Counterfactual:** the gate was green on the merged tree before the final review (Python 1919, Rust 11526 and 11624 passed) and every task review had approved. Without the experiments the race and the lost entry would have merged behind those results: each needs two git processes to interleave, which no unit test of one function sees.

**Rests on:** the plan `docs/superpowers/plans/2026-11-17-box-command.md`, the commits `5a7e8e446`, `09ffb475c` and `b48d21604`, merged to `experiments` at `b5b63213a`; memory `box-pattern-state`.

**Index row:** | W-9 | 2026-11-18 | high | a whole-branch Opus review that proves each git-safety invariant with an experiment in a throwaway repo, and fills a per-outcome table of HEAD, index and working tree | a silent revert of a peer's commit on the tip, a lying "not committed" and an entry recorded as deleted by a peer's next commit would have merged behind a green gate and nine approved task reviews | validated |
