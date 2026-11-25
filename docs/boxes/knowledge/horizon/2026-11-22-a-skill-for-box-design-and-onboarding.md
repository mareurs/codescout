---
kind: entry
status: open
title: A skill for box design and onboarding
created: 2026-11-22
entry_kind: idea
log:
- '2026-11-22 open created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
source: operator request, session of 2026-11-23, while choosing the type of a debug box
status_since: 2026-11-22
when: later
---

Today a session that must make a box, or join one, reads `codescout box`, `.codescout/harness.md` ("Making a box", "Add a verb"), the readme of a similar box and the horizon entries on templates. Choosing the type of a debug-recipes box on 2026-11-23 took about eight such reads (n=1: one session, not a measured rate).

**What exists:** three built-in templates (`issues`, `runtime`, `worklog`; `codescout box new` lists them), seven lines in `harness.md` on making a box, and the open idea [[2026-11-18-a-box-template-is-a-readme-schema-and-a-list-of-verb-names]]. No skill carries the decision.

**What is missing:** a skill that takes a subject and answers, in order:
- Does a box exist for it already (`codescout box`, then `find`)?
- Ledger or stream? A ledger never ends; a stream ends when every entry is terminal.
- Which kinds, fields and statuses, and which promotion path ends in `docs/conventions/` or another box?
- Does it need a verb, or does an entry with a fenced script do? A verb needs a Python file and a test.
- For a session that joins an existing box: run `codescout box <key>` first and read its rules.

**Rests on:** [[2026-11-18-a-box-template-is-a-readme-schema-and-a-list-of-verb-names]]. **Would show it wrong:** if the next three boxes made by sessions that do not know the skill take no more reads than this one did.
