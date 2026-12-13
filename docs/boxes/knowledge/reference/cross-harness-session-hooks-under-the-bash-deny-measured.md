---
kind: entry
status: in-force
title: 'Cross-harness session: Hooks under the Bash deny (MEASURED)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

Command hooks and `asyncRewake` hooks run and reach the model with `permissions.deny = ["Bash"]`.
The peer session also measured idle wake in an interactive run. Full deny-set findings (only
`Bash` and `Monitor` go together; `NotebookEdit` stays writable; skills with shell injection return
empty) are in the issue file above.

**Part of:** [[cross-harness-session-messaging-and-wake-paths-measured-2026]]
