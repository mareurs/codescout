---
kind: entry
status: wontfix
title: doc create run from a git root outside every project registers that root in the shared machine catalog
closed: 2026-12-20
created: 2026-11-22
entry_kind: friction
friction_kind: other
log:
- '2026-11-22 inbox created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-20 inbox -> wontfix codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 71d13fb6-69a1-4c81-a031-75bc3b531573
severity: low
status_since: 2026-12-20
tool: doc
---

Spike of a local box (box structure outside git, its own git repository as the audit), root ~/.cache/codescout-resident/codescout/local. codescout call doc create with a collection, run from that root, wrote the entry file and also a row in ~/.local/share/librarian/catalog.db: its WAL changed at 12:40:04, the second of the write, and the result carried a catalog id. The log line said current project resolved: abs_path=<the local root> umbrella=None. It also left .codescout/write.lock in the local root. Cost: a box meant to live outside git and outside the catalog cannot use the door; the scratch-box spec (2026-11-21-box-lifetimes-templates-promotion-design) already says such a box must write through the pure functions of src/librarian/lifecycle/write.rs. Until identity plan E6 the door always writes the old catalog.

## Evidence (auto)

- row 404415 · references · - · 2026-11-22 10:33:31.741 · LSP request timed out after 30s: textDocument/references — hint: The server did not respond in time. This is common during cold start or heavy indexing; retry in a moment.
- row 404375 · read_file · il1_read_overlaps_symbol · 2026-11-22 10:33:00.625 · source range overlaps named symbol(s): 'SCHEMA_VERSION', 'DERIVED_CATALOG_REL', 'derived_catalog_in' and 6 more — hint: Use symbols(name='SCHEMA_VERSION', include_body=true) to read the body directly.
- row 404368 · grep · param_not_applied · 2026-11-22 10:32:57.174 · 'output_mode' is not a parameter of grep — 'files_with_matches' was not applied — hint: grep's own spelling is mode="files" (ranked files + per-file counts, no line content); the default mode="lines" 
- row 404290 · references · missing_required_param · 2026-11-22 10:32:33.306 · missing 'symbol' parameter — hint: Name the symbol, e.g. symbol="MyStruct/my_method" for a method or symbol="my_fn" for a free function. Run symbols(name="...") first if you need the exact name-path.

## Closed

Stale: the premise is gone (read at the bytes of HEAD 523642634, 2026-12-21). The machine-wide catalog (~/.local/share/librarian/catalog.db) was deleted (d61a68179, E8-6; test `a_server_start_creates_no_catalog_file`, src/librarian/mod.rs:702). Replay in a fresh git repository with HOME redirected: a door write created docs/boxes/... and .codescout/derived.db inside the checkout and no *.db under the redirected HOME; without the .gitignore opt-in line the door refuses 'not opted in'.
