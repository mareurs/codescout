---
kind: entry
status: inbox
title: 'box check <key> verb order: ''codescout box check knowledge/adr'' checks runtime/runtime and says so only in its first line'
created: 2026-12-20
entry_kind: friction
friction_kind: other
log:
- '2026-12-20 inbox created codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: b979af4a-f3a8-4f06-8bc8-df209a3f70e3
severity: low
status_since: 2026-12-20
tool: run_command
---

**What happened:** 2026-12-20, codescout checkout. `codescout box check knowledge/adr`, `box check runtime/residuals` and `box check runtime/runtime` printed the same output: the check of `runtime/runtime` and the root box, named only in the scope line. The word after `check` was dropped with no note. I read three identical outputs as three checks until I compared their first lines. `codescout box list knowledge/adr` (the same order) lists that collection and says `read `list X` as `box X list``.

**Cause:** `run_a_verb` in `src/cli/boxes/mod.rs` re-reads the word after the verb for `list` and `show` when `root_form` is set; `check` goes to `root::check_root` with the word as an argument, which it does not read.

**Fix wanted:** a word after `check` that names a box or a collection checks that one and says how it read the call, as `list` does.
