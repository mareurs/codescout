---
kind: entry
status: fixed-verified
title: a collection readme needs a property for raw files of any type (raw_docs or a better name)
tags:
- box
- ledger
closed: 2026-11-25
created: 2026-11-24
entry_kind: friction
friction_kind: other
log:
- '2026-11-24 inbox created codescout:f47d3b58-e0be-4595-8bf4-237fc0cbce1b'
- '2026-11-25 inbox -> fixed-verified codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
session: f47d3b58-e0be-4595-8bf4-237fc0cbce1b
severity: low
status_since: 2026-11-25
tool: codescout box
---

**Idea:** Let the readme of a collection declare a folder for raw files of any type: PDFs, HTML, scans, spreadsheets, scripts, exports. A name could be `raw_docs: files/`. A better name may be `attachments` or `files_dir`, because the files are not always documents. The property is optional. A collection without it keeps today's rule: Markdown only.

**Why:** A persistent ledger outlives its sessions and collects material of every type: a signed PDF, a form, a build script, a mail export. Today `codescout box <key> check` refuses every file that is not Markdown (`<path>: is not a markdown file`). The files must live outside the box, and the entry points to them through its `path` field. The box and its files can then drift apart. See the friction `2026-11-24-box-check-refuses-non-markdown-files-so-an-entry-of-a`.

**What the property would give:**
- `check` skips the declared folder, and it finds an entry whose `path` points to a missing file there.
- `box end` and `promote` move the files of an entry together with the entry.
- A subfolder per entry (`<raw_docs>/<entry-slug>/`) is the convention. `check` reports a subfolder that has no entry.
- `box <key> add` takes an `--attach <file>` flag that copies the file into the folder and sets `path`.
- The hot view and `show` list the files of an entry.

**Owner preference (2026-11-24):** raw documents should not be committed by default. The folder is then gitignored, and the files exist on one machine only. A collection could choose per readme: tracked or ignored. Today a nested `.gitignore` with `*` does this by hand.

**Limits to decide:** a size cap per file, because the folder is committed; a rule for secrets (a scan with an IBAN must not be committed, so a gitignored variant of the folder may be needed); how the derived index treats the folder.

## Now

2026-11-24: designed and approved in `docs/superpowers/specs/2026-11-24-box-memories-and-attachments-design.md` (approach A). Raw files are files of an entry in `files/<entry-key>/`, local (gitignored) by default; `--attach <file> [--track]` on `add` and `edit`. No readme key: one default for every box. The plan follows.

## Closed

Fixed by the box memories and entry files feature (commits 878444c49 to 32afcea9c on experiments; spec and plan of 2026-11-24). Raw files and scripts are files of an entry: `files/<entry-key>/` committed, `.hidden/<entry-key>/` never committed; `add` and `edit` take `--attach F [--hidden]`.
