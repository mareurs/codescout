---
kind: entry
status: fixed-verified
title: 'box check <key> verb order: ''codescout box check knowledge/adr'' checks runtime/runtime and says so only in its first line'
closed: 2026-12-20
created: 2026-12-20
entry_kind: friction
friction_kind: other
log:
- '2026-12-20 inbox created codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-20 inbox -> fixed-verified codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: b979af4a-f3a8-4f06-8bc8-df209a3f70e3
severity: low
status_since: 2026-12-20
tool: run_command
---

**What happened:** 2026-12-20, codescout checkout. `codescout box check knowledge/adr`, `box check runtime/residuals` and `box check runtime/runtime` printed the same output: the check of `runtime/runtime` and the root box, named only in the scope line. The word after `check` was dropped with no note. I read three identical outputs as three checks until I compared their first lines. `codescout box list knowledge/adr` (the same order) lists that collection and says `read `list X` as `box X list``.

**Cause:** `run_a_verb` in `src/cli/boxes/mod.rs` re-reads the word after the verb for `list` and `show` when `root_form` is set; `check` goes to `root::check_root` with the word as an argument, which it does not read.

**Fix wanted:** a word after `check` that names a box or a collection checks that one and says how it read the call, as `list` does.

## Closed

Fixed in 64d2d39b2, merged into experiments as 3df596ffb: `run_a_verb` reads a word after `check` that names a box or a collection as `box <that> check`, as it did for `list`, and `root::refusal` lets that form run with no root ledger. Test `check_with_the_collection_after_the_verb_checks_that_collection`. Live replay 2026-12-20 with a debug build of 3df596ffb in this checkout: `box check knowledge/adr` printed `check: knowledge/adr (docs/boxes/knowledge/adr)` and `note: read `check knowledge/adr` as `box knowledge/adr check``.
