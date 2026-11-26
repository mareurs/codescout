---
kind: entry
status: fixed
title: constitution-check reads rules from augmentation params, while doc create/update refuse a params write, so a constitution cannot be created
closed: 2026-11-26
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:ce0a6936-5650-4ce2-bd20-10d01f955692'
- '2026-11-26 open -> fixed codescout:3cd6fb7f-6114-4f00-ab36-14fac1c335e4'
status_since: 2026-11-26
---

**What happened (codescout 0.15.0, branch `experiments`):** `src/librarian/tools/constitution_check.rs` (`find_matching_rules`, `find_global_rules`) finds trackers tagged `constitution` with `augmentation::get`, requires `entry_collection == "rules"` and reads `params.rules`. `codescout constitution-check` and the `codescout-companion` guard and brief hooks use it. At the same time `src/librarian/tools/params_refusal.rs` (`params_write_refusal`) makes `doc create` and `doc update` refuse a params write: "keeps its entries in augmentation params, which codescout does not write; move the ledger into a box".

**Effect:** the reader needs data that the only writer refuses. `/sdd:sdd-init` cannot create the constitution tracker, so strict SDD cannot be set up on a new repository. In claude-plugins `tests/test-skill-call-legality.sh` fails 3 cases (`sdd/commands/sdd-init.md:34`, `review.md:19`, `review.md:20`) and `release.sh` stops at its test gate. claude-plugins bug: `2026-11-25-sdd-sdd-init-and-review-create-the-constitution-tracker-with`.

**Not known:** whether a repository that already holds a constitution (old params in a catalog) still reads right. No test creates a constitution with the refusal in place.

**Fix direction (a decision for the codescout side):** a box template or a collection for constitution rules (path scopes, supersede not delete) and a `constitution-check` that reads it; then `sdd-init`, `review`, the guard and brief hooks and `case_sdd_calls` follow in claude-plugins. Related: the 2026-07-06 constitution tracker design and plan under `docs/superpowers/`.

**Repro:** in a git repo, run the `doc(action="create", ..., augment={"entry_collection": "rules", "params": {...}})` call of `sdd/commands/sdd-init.md`: it is refused.

## Fix provenance

- **SHA:** `f5f9608650542364a630d289789dd6d1eeb8a82f` (`experiments`)
- **patch-id:** `be923a2896532987bcc93cb725b27b4c09f52641`

## Closed

Fixed in f5f960865 (patch-id be923a2896532987bcc93cb725b27b4c09f52641). constitution-check reads the constitution box collection; codescout box new constitution makes it. Regression tests: src/librarian/tools/constitution_check.rs (eight cases, written first and red against an empty reader); end to end with the real binary: box new, box add (with and without paths), constitution-check.

Answer to "Not known": a repository whose constitution still lives in tracker params is no longer read (the old reader is replaced, not kept beside the new one). Its rules must move into the box.

claude-plugins side: done in claude-plugins a2400a1 (sdd-init, review and case_constitution_box use the box; test-skill-call-legality 85 passed). Open here: tracker_design still advertises entry_collection for failure_table, audit_issues and task_list, which the writers refuse.
