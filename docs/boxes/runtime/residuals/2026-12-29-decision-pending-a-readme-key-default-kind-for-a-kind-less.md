---
kind: entry
status: done
title: 'decision pending: a readme key default_kind for a kind-less box add (needs the operator''s answer)'
closed: 2026-12-30
created: 2026-12-29
entry_kind: residual
log:
- '2026-12-29 open created codescout:d3812263-829c-4edc-afdb-7fa2fc8c67ac'
- '2026-12-30 open -> done codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
status_since: 2026-12-30
---

Proposal made on 2026-12-19, not approved yet: a readme may declare default_kind: <a kind of entry_kinds>; a kind-less `box add` in such a collection takes it and prints a note: line; without the key the refusal stays. Evidence: 10 refusals in this project (adr 5, residuals 5), the retry always picks the same kind per collection, and entry_kind cannot be changed after add. It amends the "Still refused" paragraph of the ADR 2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it (the operator kept that refusal on 2026-12-18). Build only after an explicit answer; then declare it for knowledge/adr (decision), runtime/residuals (residual), runtime/runtime (note) and re-measure kind-missing from the FR-19 query after 7 days.

**Promoted from:** scratch box of session b979af4a-f3a8-4f06-8bc8-df209a3f70e3, entry 2026-12-19-decision-pending-a-readme-key-default-kind-for-a-kind-less (moved by the root view of session d3812263-829c-4edc-afdb-7fa2fc8c67ac)

## Closed

Decided and built: the amendment of 2026-12-20 in [[2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it]] adopts default_kind, and the readmes of knowledge/adr, runtime/residuals and runtime/runtime declare it.
