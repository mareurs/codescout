---
kind: entry
status: not-a-friction
title: box check refuses non-markdown files, so an entry of a persistent ledger cannot keep its attachments in the box
tags:
- box
- ledger
closed: 2026-11-27
created: 2026-11-24
entry_kind: friction
friction_kind: other
log:
- '2026-11-24 inbox created codescout:f47d3b58-e0be-4595-8bf4-237fc0cbce1b'
- '2026-11-27 inbox -> not-a-friction codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
session: f47d3b58-e0be-4595-8bf4-237fc0cbce1b
severity: low
status_since: 2026-11-27
tool: codescout box check
---

**Observed:** A persistent ledger (a never-ending collection, lifetime: ledger) holds client documents. One entry needed an HTML form, its PDF and the build script. I put them in a subfolder of the collection folder. `codescout box <key> check` then reported 3 problems, one per file: `<path>: is not a markdown file`. The check scans the whole collection folder and accepts only Markdown.

**Expected:** A file that belongs to a box lives in that box. This matters most for persistent ledgers, because they outlive the sessions that write to them. An entry of kind `doc` or `script` can point to a file only through its `path` field, and that file has to live outside the box.

**Workaround used:** The files sit in a sibling folder next to the collection folder (`<ledgers>/<key>-files/<entry-slug>/`). The `path` field of the entry points to them. `check` is clean. The box and its attachments can drift apart: a `box end` or a `promote` moves the entry and leaves the attachments behind.

**Idea:** Let a collection readme declare an attachment folder (for example `attachments: files/`). Then `check` skips non-Markdown files there, and `box end` and `promote` move them together with the entry. Another option: one folder per entry (an entry `<slug>/entry.md` with its files beside it).

## Closed

Both ideas of the entry exist now, so a persistent ledger can keep an entry's files in the box.

Live run this session, in a throwaway repo (private HOME and catalog): `codescout box bugs add --title "Needs a form" --attach form.html` copied the file to `docs/boxes/bugs/bugs/files/2026-11-27-needs-a-form/form.html`, committed it with the entry, and `codescout box bugs check` then said `no findings`. The `files/<entry-key>/` folder is the per-entry folder the entry asked for. `promote` moves `files/<old key>/` to the new key (`promote_moves_the_files_and_rewrites_the_links_of_the_new_entry`; `promote_to_file_leaves_the_files_and_says_so`; `check_of_a_box_with_entry_files_is_clean`: all pass in a targeted run). `end` writes one line into the readme and moves no file (`src/cli/boxes/end.rs` header), so the files never drift from the entry.

Limits: I did not run `promote` live (the bugs box declares no `promoted` status), only its tests. A file that someone puts into the collection folder by hand, outside `files/`, is still reported by `check` as not markdown. The runs used the PATH binary 0.15.0, which may be older than HEAD; the tests and the sources are HEAD's.
