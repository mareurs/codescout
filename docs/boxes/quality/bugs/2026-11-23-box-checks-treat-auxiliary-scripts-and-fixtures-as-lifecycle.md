---
kind: entry
status: superseded
title: Box checks treat auxiliary scripts and fixtures as lifecycle entries
closed: 2026-11-26
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:anonymous'
- '2026-11-26 open -> superseded codescout:anonymous'
status_since: 2026-11-26
---

**Summary:** A box cannot keep its own scripts and fixtures under its `scripts/` subtree without producing false lifecycle-entry diagnostics.

**Symptom:** `codescout box check` exits 1. `scripts/evidence_agent_eval/acceptance.py` is reported as `is not a markdown file`, and `scripts/evidence_agent_eval/fixtures/local-corpus/area.md` is reported for missing lifecycle fields. Python caches also produce findings.

**Reproduction:** On Codescout 0.15.0 run `codescout box --project /home/marius/.codex/worktrees/e511/report-poc agent-refactoring check`. Observed on report-poc feature worktree HEAD `8b80b306642d895b1b870e153910d7f5fde6d1e9` with uncommitted box artifacts. A minimal regression fixture could use a worklog with a valid lifecycle entry, a Python helper and Markdown fixture under its `scripts/` directory, and a malformed lifecycle entry in the collection root.

**Evidence:** The real command exited 1 with 63 diagnostics on the reproduced run. This total includes legitimate diagnostics for loose Markdown trackers and specs in the root, so it is not a count of script false positives.

**Expected:** Allow box-owned auxiliary files to remain beside the worklog under its `scripts/` subtree, outside lifecycle discovery. A malformed lifecycle entry in the collection root should still be diagnosed.

**Root cause:** Runtime evidence is consistent with recursive discovery crossing into the auxiliary subtree. Source location has not been established.

## Closed

The adopted design recorded in [[2026-11-24-a-box-carries-helper-scripts-that-are-not-verbs-a-readme]] gives a box helper and its fixtures to an owning entry under files/<entry-key>/. Verified with copies of the report-poc acceptance.py and its nested Markdown corpus fixture in a scratch checkout using the new box layout. The same data reproduced two placement findings in scripts/ (exit 1), became clean in files/evaluation-harness/ (exit 0), and still left the malformed collection-root entry as the sole finding after it was added (exit 1). The report-poc checkout still uses the legacy tracker layout; the verification copied the two assets and did not migrate the checkout.
