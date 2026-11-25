---
kind: entry
status: open
title: The door cannot rewrite anchors or set created, so a box verb cannot heal a moved anchor or migrate old dates
created: 2026-11-22
entry_kind: idea
log:
- '2026-11-22 open created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
source: docs/superpowers/plans/2026-11-23-adr-box.md
status_since: 2026-11-22
when: later
---

**What exists:** the Rust write path can rewrite anchors and set created dates: `RenderRules` and `EntryDates` in `src/librarian/lifecycle/write.rs`, used by the tracker migration.

**What is missing:** a door path for a box verb. `codescout.doc.update` cannot write `anchors` or `created` (`src/librarian/lifecycle/write/tests.rs:681-684`). So `adr heal` cannot repair a moved whole-file anchor and prints the `reaffirm` command instead, and the ADR migration cannot keep the original date in `created` (it goes into `**Context:**`).

**Source:** the ADR box plan, `docs/superpowers/plans/2026-11-23-adr-box.md`, task 3.
