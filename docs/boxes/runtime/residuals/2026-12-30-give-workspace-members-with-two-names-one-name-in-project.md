---
kind: entry
status: open
title: Give workspace members with two names one name in project.toml and run migrate-memories --in-place
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: b58cd5e91
status_since: 2026-12-30
---

Now that release `b02c8e674` (including `b58cd5e91` and `b8989ba9c`) is installed, workspace members whose declared workspace `id` differs from their own `project.toml` or directory name can be aligned by the operator: run `codescout index --verify` in each member, set `name = "<id>"` in `<member>/.codescout/project.toml`, and run `codescout migrate-memories --in-place` and `codescout index`.
