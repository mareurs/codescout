---
kind: entry
status: live
title: How many members does each defect class of the clusters ledger have?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- ledger-health
---

**Measures:** Per-class membership counts for `docs/trackers/issue-clusters.md`, **derived rather than stored** — the ledger stopped storing `n` on 2026-09-02 because a stored copy in a file 22 classes share made every bug filer edit it

**Run:** `python3 scripts/probe-cluster-census.py [--source index\|worktree\|head] [--json]`. The script stays where it is: it loads `scripts/pre-commit-ledger-counts.py` from the same folder, a commit hook that `scripts/pre-commit-run.sh` and `.github/workflows/ci.yml` run.

**Know before you run it:** **It reports `n` and REFUSES to compute promotability, which is the row's most important line.** The threshold is n≥3 across ≥2 SUBSYSTEMS; `n` is exact, and subsystem spread has **no machine-readable source** in this corpus — verified 2026-09-02, the only tag families on bug files are `cluster/` and `docs/`, and spread is adjudicated by hand into `**Promotes to:**` prose. So a class showing `n≥3` with no verdict is a prompt to adjudicate, never a finding that it qualifies. **Re-derives nothing:** `valid_slugs`, `bug_files`, `cluster_tags` and `actual_counts` are imported from `pre-commit-ledger-counts.py`, itself pinned against the Rust by `the_ledger_parsers_agree_on_a_fixture` — so if these numbers are wrong the gate is wrong too, and they cannot drift apart silently. Population is `git ls-files`, so a peer's untracked in-flight bug file is invisible ⇒ every count is a **floor**. **And the default source is not a commit:** `worktree` folds in every other session's uncommitted edits, describing a tree that exists at no commit and is self-consistent from inside any one session — so the probe derives all three sources and names any class where they disagree rather than leaving the reader to know to ask (raised by `codescout-00` from a live instance where a budget constant's slack was measured against another session's uncommitted 31 bytes). Use `--source=head` for a number you can publish

**Row source:** [`scripts/probe-cluster-census.py`](../../../../scripts/probe-cluster-census.py)
