---
kind: entry
status: open
title: 'box-files: the plan missed the key gate listing'
created: 2026-11-24
entry_kind: friction
log:
- '2026-11-24 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-24
---

**What happened:** The plan named seven `ls-files` sites for Task 1. A grep of `src/` found an eighth that feeds keys: `src/cli/key_gate.rs:164` `list_md_in_index` lists the whole index, so a committed `files/<k>/readme.md` would take a key at commit time.

**What I did:** Added `key_gate.rs` to Task 1's file list before dispatch.

**Worth keeping:** Count the `ls-files` sites with a grep over `src/`, not from memory of one module.
