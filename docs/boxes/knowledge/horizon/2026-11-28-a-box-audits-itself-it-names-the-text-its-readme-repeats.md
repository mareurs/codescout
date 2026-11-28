---
kind: entry
status: open
title: 'A box audits itself: it names the text its readme repeats from the core, a template or a sibling, and the room it has left'
created: 2026-11-28
entry_kind: idea
log:
- '2026-11-28 open created codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
status_since: 2026-11-28
---

**Source:** the operator, 2026-11-28, while the readme-served-once design was written (`docs/superpowers/specs/2026-11-28-box-readme-served-once-design.md`). The operator sees nothing broken, does not want to waste tokens, and sees the readmes grow.

**Rests on:** [[2026-11-22-the-door-cannot-rewrite-anchors-or-set-created-so-a-box-verb]] (only for the repairs that move an anchor).

**What exists today:** `check` reports a readme body above the cap (3000 bytes after the design above lands) and, from 2700, a note with the number. `heal.py` of the `adr` box repairs a finding that has one correct reading (`F7`) and prints the command for one that needs a judgment (`F6`). The open view names the template and its version (`template: probes, version 1`). On 2026-11-28, 8456 bytes of readme text in 11 boxes were byte-identical to their template, and 4 boxes named a template that does not exist.

**What is missing:** a per-box audit that runs by itself in `check` and says what to cut. It would name (1) a readme line that a template section, the core card or a sibling readme already holds (a line of 25 characters or more that occurs in two readmes is the first rule), (2) a template whose version is newer than the box's stamp, (3) a template name that resolves to nothing, (4) the room left under the cap. It prints; it never rewrites a readme. A person or an agent cuts, after reading the line.

**What it costs:** a rule set in `check` (the lines above are the first four) and a test per rule. The repeat rule needs one agreed splitter; the design above puts it in `src/librarian/lifecycle/write.rs`.

**What would show it wrong:** the note appears in most boxes and nobody acts on it, or an agent cuts a line the audit named and the rule behind it was lost.
