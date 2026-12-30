---
kind: entry
status: done
title: Three of 11 SIGABRT cores still have no crash.log line
closed: 2026-12-30
created: 2026-12-21
entry_kind: residual
log:
- '2026-12-21 open created codescout:5b880715-2b52-407d-8ea2-8d8b1de8e94b'
- '2026-12-30 open -> done codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
status_since: 2026-12-30
---

Three of the 11 SIGABRT cores (pids 273682, 1702503, 2204945) still have no crash.log line. The explanation (`sync_append` does not create `.codescout/`) was read from code, not checked against a core. Update 2026-12-21: 3 more CLI cores (23:35:25 box --help, 23:35:44 index --status, 00:17:43 box --help) on the 21:05 binary left no crash.log line; the first two hold 'failed printing to stdout: Broken pipe' in their memory (same closed-pipe panic). The hook does write when cwd has .codescout/ (my probe at 01:51 wrote a full line).

**Promoted from:** scratch box of session efe9e4c6-e149-4841-bca8-37df01d29fd8, entry 2026-12-20-three-of-11-sigabrt-cores-still-have-no-crash-log-line (moved by the root view of session 5b880715-2b52-407d-8ea2-8d8b1de8e94b)

## Closed

Duplicate of the open bug [[2026-12-20-three-of-eleven-sigabrt-cores-of-codescout-have-no-crash-log]], which holds the same three pids.
