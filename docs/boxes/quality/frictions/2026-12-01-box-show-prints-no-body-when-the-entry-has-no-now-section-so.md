---
kind: entry
status: fixed-verified
title: box show prints no body when the entry has no Now section, so reading any friction or idea takes a second call
closed: 2026-12-11
created: 2026-12-01
entry_kind: friction
friction_kind: other
log:
- '2026-12-01 inbox created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-11 inbox -> fixed-verified codescout:2e44c4f3-0c75-4406-8595-2edd5c9accba'
session: 648b7f33-a105-4903-aafc-63966f8241ed
severity: low
status_since: 2026-12-11
tool: codescout box
---

**What happened:** `codescout box quality/frictions show <entry>` printed the path and "no Now section; sections: none (--section <heading> or --full)", and no text. Three of three entries I opened this session needed a second call with `--full`.

**What I did:** called `show --full` for each.

**Worth keeping:** when an entry has no Now section and its body is short, `show` should print the body.

## Evidence (auto)

- row 519888 · symbols · path_not_found · 2026-12-01 10:38:31.244 · path not found: <project>/src/tools/onboarding — hint: Use tree to explore the directory structure, or symbols(path) to list symbols in a file or directory. Nearest existing d
- row 519884 · call:box recon/lessons · - · 2026-12-01 10:38:29.611 · exit code 2: box codescout/recon has no verb "lessons"; its verbs: none

## Now

2026-12-08: Plain `box show` returned only section names for this entry before the fix. In both text and JSON, `show` now returns the whole nonempty body up to 2,048 bytes when there is no `Now` section. Longer bodies still list headings in the terminal, with `--section` and `--full` available. The show tests passed, including bodies of 2,048 and 2,049 bytes, the `Nowhere` heading, and the existing explicit reads. Keep this entry in the inbox pending a live recovery measurement.

## Closed

Fixed by 81af5f82a (2026-12-08 21:46:54 UTC). Live check 2026-12-11: plain `box show` on three frictions without a Now section (bodies up to 1.6 KB) printed the body in one call. Usage measurement, `tool_calls` with tool_name call:box and verb show, from the fix time to 2026-12-11: every plain show that a `--full` or `--section` show of the same entry followed within 300 s was an entry the fix does not cover: three have a Now section, three have a body over 2,048 bytes without one (3.1, 4.3 and 5.7 KB). No entry of the covered class, a body of 2,048 bytes or less and no Now, was read twice. The pre-fix window cannot be split by body size from the usage rows, so there is no before/after rate.
