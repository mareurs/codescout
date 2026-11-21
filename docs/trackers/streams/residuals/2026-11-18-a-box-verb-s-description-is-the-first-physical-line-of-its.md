---
kind: entry
status: wontfix
title: A box verb's description is the first physical line of its docstring
closed: 2026-11-21
created: 2026-11-18
direction: box
entry_kind: finding
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-21 open -> wontfix codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: .codescout/harness.md
status_since: 2026-11-21
---

**Observed 2026-11-18:** the first version of the `measure-usage` docstring wrapped its first sentence over two lines. `codescout box residuals` then listed the verb with the sentence cut at the end of the first line (`... the runs of codescout py, codescout call doc`). `.codescout/harness.md` says the first line of the module docstring is the description, so this is documented, but nothing warns an author who wraps the line.

**Fixed in the verb** by a one-line summary followed by a blank line.

**Idea:** `codescout box <key> check` could report a verb whose first docstring line does not end with a full stop, or the listing could take the first sentence.

**Closed 2026-11-21 (operator: 'ok'), wontfix:** the rule is written in `.codescout/harness.md` (section Add a verb, step 1) and the verb is fixed. The problem appeared once. No check was added.
