---
kind: entry
status: open
title: 'BL-85: worktree removal gate final scan flake: read the new diagnostic on recurrence'
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
status_since: 2026-12-18
---

**Phase:** 2. **Bug:** [[2026-11-27-the-worktree-removal-gate-can-fail-on-its-final-process-scan]]

**Next:** Leave open with the new diagnostic; on recurrence read phase, exit status and elapsed ms. Do not call it fixed.

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: 88a14b73b adds scan phase, exit status and elapsed ms to the message (scripts/worktree-remove.sh:499,504); the intermittent failure has no known root cause and has not recurred.
