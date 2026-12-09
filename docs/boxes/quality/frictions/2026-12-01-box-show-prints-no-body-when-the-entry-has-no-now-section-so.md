---
kind: entry
status: inbox
title: box show prints no body when the entry has no Now section, so reading any friction or idea takes a second call
created: 2026-12-01
entry_kind: friction
friction_kind: other
log:
- '2026-12-01 inbox created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
session: 648b7f33-a105-4903-aafc-63966f8241ed
severity: low
status_since: 2026-12-01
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
