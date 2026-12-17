---
kind: entry
status: duplicate
title: 'box new with a template folder refuses one check per call: summary over 100 chars, then exit_when missing for a stream; neither is in the box-layout skill''s list of refusals'
closed: 2026-12-17
created: 2026-12-14
entry_kind: friction
friction_kind: other
log:
- '2026-12-14 inbox created codescout:84c51ca4-49ab-4cdf-80eb-a741914a799f'
- '2026-12-17 inbox -> duplicate codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: 84c51ca4-49ab-4cdf-80eb-a741914a799f
severity: low
status_since: 2026-12-17
tool: codescout box new
---

## Evidence (auto)

- row 601897 · symbols · path_not_found · 2026-12-14 12:00:28.720 · path not found: <project>/src/librarian/lifecycle/timeline/judge.rs — hint: Use tree to explore the directory structure, or symbols(path) to list symbols in a file or director

## Closed

Duplicate of 2026-12-13-box-new-reports-one-problem-of-a-template-folder-per-call-so (same refusal). The entry holds a title and one unrelated auto-evidence row, no steps. The cause was fixed in 322d03b6e on 2026-12-15 and reproduced as fixed on 2026-12-17.
