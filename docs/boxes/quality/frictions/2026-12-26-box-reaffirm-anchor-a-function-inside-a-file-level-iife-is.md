---
kind: entry
status: inbox
title: 'box reaffirm --anchor: a function inside a file-level IIFE is ''not found'', and the hint says to commit a file that is already committed'
created: 2026-12-26
entry_kind: friction
friction_kind: other
log:
- '2026-12-26 inbox created codescout:2e933b1a-0cc4-4d3c-ba14-82e045d4d6bf'
session: 2e933b1a-0cc4-4d3c-ba14-82e045d4d6bf
severity: low
status_since: 2026-12-26
tool: box
---

Reproduction: a JavaScript file whose whole body is one IIFE `(() => { function helper() {} })();`, committed. `codescout box <box> reaffirm <entry> --anchor path/file.js#helper` answers "NOT DONE — anchor: symbol `helper` not found in the file" and then "an anchor names a file that is committed as it is: commit the file first, then repeat the call". The file is committed and clean, so the hint sends the agent to a commit that changes nothing. `symbols(path, name="helper")` finds the function under the name path `<function>/helper`. Expected: the refusal names the name path that would match (or the anchor resolves a bare name that is unique in the file), and it leaves out the commit hint when the file equals HEAD. Workaround used: anchor another symbol.
