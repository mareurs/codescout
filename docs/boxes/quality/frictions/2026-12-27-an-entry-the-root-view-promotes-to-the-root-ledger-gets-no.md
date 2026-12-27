---
kind: entry
status: inbox
title: An entry the root view promotes to the root ledger gets no topics, and box check then lists it as a finding
created: 2026-12-27
entry_kind: friction
log:
- '2026-12-27 inbox created codescout:7ad436d6-1b19-415e-9dc8-5b34b7b0d57f'
severity: low
status_since: 2026-12-27
---

**What happens:** the promote step files a `question`, a `ruling` (as `decision`) or, where the role says so, a `friction` in `runtime/runtime` with no `topics`. `codescout box check` lists each open entry with no topic (`without_topic`, src/cli/boxes/root.rs). `add` prints a note that asks for a topic; the promote step drops it, so nobody is told.

**Seen:** 2026-12-27, build 95cede0bf: one friction promoted, then `check` listed it under "entries with no topic".

**Proposal:** leave the entries that carry a `**Promoted from:**` line out of that finding, or let `scratch add` take the topic and carry it over. Not decided.
