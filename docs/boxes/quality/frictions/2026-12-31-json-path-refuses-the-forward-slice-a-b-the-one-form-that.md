---
kind: entry
status: inbox
title: json_path refuses the forward slice [a:b], the one form that models write by themselves
created: 2026-12-31
entry_kind: friction
friction_kind: other
log:
- '2026-12-31 inbox created codescout:82e667fc-d86d-4a9f-a136-54b9d8fa74e9'
session: 82e667fc-d86d-4a9f-a136-54b9d8fa74e9
severity: low
status_since: 2026-12-31
tool: read_file
---

`json_path` refuses a forward slice such as `$.rows[8:11]`. In a test with 240 first calls on overflow buffers (three models), all 5 refused calls had this form. All 5 came from the arm that did not see the guide section "Reading a buffer". With the section one model asked for `$.rows[*]` instead, in 3 of 4 calls: a page that ends before the wanted rows. `jq '.rows[8:11]' @tool_*` works, and another model used it, but the section names `jq` only for `@cmd_*` and `@file_*`.

Options: accept `[a:b]`, or let the section and the refusal name `jq` for `@tool_*`.

Weight: low. In real use since 2026-12-01, 3 slices were refused in about 12,100 `json_path` calls, with the section present.
