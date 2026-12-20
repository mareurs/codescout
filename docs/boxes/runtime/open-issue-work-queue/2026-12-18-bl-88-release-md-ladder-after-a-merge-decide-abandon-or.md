---
kind: entry
status: open
title: 'BL-88: RELEASE.md ladder after a merge: decide abandon or rebase'
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
status_since: 2026-12-18
---

**Phase:** 3. **Bug:** [[2026-12-17-a-merge-kills-the-release-md-ladder-and-the-ladder-s-own]]

**Next:** Decide: the ladder is abandoned on divergence, or reconciliation becomes a rebase; the one-line is-ancestor precheck at RELEASE.md:431 is doc-only and safe either way.

**Status note:** the precheck half is done: e08935f22 (2026-12-18) put the `merge-base --is-ancestor` requirement and the linear-stack statement into docs/RELEASE.md:441-450, and the bug is closed fixed (2026-12-20). What stays is the decision: abandon the ladder on divergence, or make reconciliation a rebase. Until then the documented behaviour is one operator authorisation for the merge.
