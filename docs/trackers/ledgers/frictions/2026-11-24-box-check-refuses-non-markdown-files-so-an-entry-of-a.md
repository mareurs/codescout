---
kind: entry
status: inbox
title: box check refuses non-markdown files, so an entry of a persistent ledger cannot keep its attachments in the box
tags:
- box
- ledger
created: 2026-11-24
entry_kind: friction
friction_kind: other
log:
- '2026-11-24 inbox created codescout:f47d3b58-e0be-4595-8bf4-237fc0cbce1b'
session: f47d3b58-e0be-4595-8bf4-237fc0cbce1b
severity: low
status_since: 2026-11-24
tool: codescout box check
---

**Observed:** A persistent ledger (a never-ending collection, lifetime: ledger) holds client documents. One entry needed an HTML form, its PDF and the build script. I put them in a subfolder of the collection folder. `codescout box <key> check` then reported 3 problems, one per file: `<path>: is not a markdown file`. The check scans the whole collection folder and accepts only Markdown.

**Expected:** A file that belongs to a box lives in that box. This matters most for persistent ledgers, because they outlive the sessions that write to them. An entry of kind `doc` or `script` can point to a file only through its `path` field, and that file has to live outside the box.

**Workaround used:** The files sit in a sibling folder next to the collection folder (`<ledgers>/<key>-files/<entry-slug>/`). The `path` field of the entry points to them. `check` is clean. The box and its attachments can drift apart: a `box end` or a `promote` moves the entry and leaves the attachments behind.

**Idea:** Let a collection readme declare an attachment folder (for example `attachments: files/`). Then `check` skips non-Markdown files there, and `box end` and `promote` move them together with the entry. Another option: one folder per entry (an entry `<slug>/entry.md` with its files beside it).
