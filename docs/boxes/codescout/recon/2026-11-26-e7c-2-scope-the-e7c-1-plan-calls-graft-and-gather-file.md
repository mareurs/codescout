---
kind: entry
status: done
title: 'e7c-2 scope: the E7c-1 plan calls graft and gather file operations, the spec removes graft and gather writes nothing'
closed: 2026-12-24
created: 2026-11-26
entry_kind: friction
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The E7c-1 plan (header, lines 7, 15 and 21) says E7c-2 turns `move`, `rekey_prefix`, `gather` and `graft` into file operations. The spec `2026-11-11-repo-relative-artifact-key-design.md` line 325 says `doc(graft)`, `fix=prune_missing` and `fix=rehome` are removed ("no rows exist to graft"), line 327 says `rekey_prefix` stays as a file rewrite, and line 400 says `doc(move)` becomes a rename. `gather` is not in the spec. In code it is a read-set action: `src/librarian/tools/refresh.rs` reads the row and the augmentation row, and `write_guard_tests.rs` exempts only `move`, `graft` and `rekey_prefix` (`EXEMPT_UNTIL_E7C2`), so the closed-set test counts three writers, not four.

**What I did:** Wrote the three-writer scope into the E7c-2 brainstorm and asked the operator whether `graft` is removed (spec) or kept as a file operation (plan).

**Worth keeping:** a plan that names the next plan's scope in one line must be checked against the spec's "Tools that change meaning" section before it is repeated; the summary of E7c-1 repeated the plan's four-verb wording without that check.

## Closed

The work it describes has ended. E7c-2 landed. (src/librarian/tools/write_guard_tests.rs:364 graft_is_not_a_doc_action)
