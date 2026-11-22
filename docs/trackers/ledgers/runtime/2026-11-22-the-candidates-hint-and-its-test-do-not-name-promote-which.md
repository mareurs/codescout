---
kind: entry
status: done
title: 'The candidates hint and its test do not name promote, which now exists: update both'
closed: 2026-11-22
created: 2026-11-22
entry_kind: residual
log:
- '2026-11-22 open created codescout:a9feb838-baf7-46d9-b01c-80a39ee1f6d5'
- '2026-11-22 open -> done codescout:a9feb838-baf7-46d9-b01c-80a39ee1f6d5'
status_since: 2026-11-22
topics:
- default-box
---

The root check's hint for a box candidate (src/cli/boxes/root.rs, the line that starts `to grow a box: make it with codescout box new ...`) teaches `box new` plus a hand-written `**Grown from:** [[runtime]]` line. A test in the same file (`assert!(!text.contains("promote"))`, near line 633) pins that the hint does not name `promote`, because the verb did not exist when the hint was written. It exists now (`codescout box promote <entry> --to <box>`). Update the hint to name it, and flip the test. The same sentence is in .codescout/harness.md and .codescout/system-prompt.md, and a test may pin their wording: grep before editing.

## Closed

Done in commit 9da5c6380. The hint of `render_candidates` (`src/cli/boxes/root.rs`) now has the line `to move an entry into it: codescout box promote <entry> --to <key>`, and the test asserts it where it asserted the opposite. The same sentence in `.codescout/system-prompt.md` now names the step too. The box tests (601) and the prompt-surface tests (5) pass. `.codescout/harness.md` needed no change: it describes `promote` in full and has no grow sentence.
