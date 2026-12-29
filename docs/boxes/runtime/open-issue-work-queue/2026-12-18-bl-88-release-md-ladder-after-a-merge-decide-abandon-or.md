---
kind: entry
status: done
title: 'BL-88: RELEASE.md ladder after a merge: decide abandon or rebase'
closed: 2026-12-29
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-29 open -> done codescout:11524cc6-514a-433f-9da3-1e332885a596'
status_since: 2026-12-29
---

**Phase:** 3. **Bug:** [[2026-12-17-a-merge-kills-the-release-md-ladder-and-the-ladder-s-own]]

**Next:** Decide: the ladder is abandoned on divergence, or reconciliation becomes a rebase; the one-line is-ancestor precheck at RELEASE.md:431 is doc-only and safe either way.

**Status note:** the precheck half is done: e08935f22 (2026-12-18) put the `merge-base --is-ancestor` requirement and the linear-stack statement into docs/RELEASE.md:441-450, and the bug is closed fixed (2026-12-20). What stays is the decision: abandon the ladder on divergence, or make reconciliation a rebase. Until then the documented behaviour is one operator authorisation for the merge.

## Closed

The operator's decision, given through a delegate on 2026-12-29: keep the documented rule. After a merge that reconciles a divergence the ladder is given up for that stack, and the operator authorises the merge with everything under it, once. docs/RELEASE.md already says so, so no text changes.
