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

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: docs/RELEASE.md:430-434 gives only `rev-list --count origin/<branch>..<your-sha>` must be 1; no `merge-base --is-ancestor` in the file.
