---
kind: collection
title: System recipes
commit: new-entries
entry_kinds:
- recipe
fields:
  question:
    type: scalar
  reads:
    type: enum
    values:
    - usage-db
    - derived-db
    - log
    - code
    - transcripts
    - other
  last_run:
    type: scalar
initial_status: open
key_style: dated
lifetime: ledger
owner: whoever runs or operates codescout
statuses:
  open: open
  stale: open
  dropped: terminal
template: system-recipes-template
template_version: 1
---

# System recipes

Scripts that answer one question about codescout as it runs: what a tool costs, what a store holds, what the servers and language servers do. Written while a task needed the answer, kept so that the next session runs them instead of writing them again. A recipe reads; it never changes the system.

Not here: a procedure or a pitfall of debugging and measuring (`system/debug`), a probe of a box (`<box>/probes`), a bug (`quality/bugs`). Run `codescout box system/recipes find "<words>"` before you write a script.

## What goes in an entry

- **Question:** the one question the script answers (also the `question` field).
- **Run:** the command, from the repository root, with its arguments.
- **Reads:** where it reads (the `reads` field) and what it assumes: a table, a window, a client.
- **Blind spot:** what its answer cannot see. A recipe without it is not ready.
- **Last result:** the output of the last run, short, with its date in `last_run`.

## Persist or not

The script is a file of the entry. `--attach <file>` commits it in `files/<entry-key>/`; `--attach <file> --hidden` keeps it in `.hidden/<entry-key>/`, outside git, for a script that holds a private path or is not yet worth keeping. To persist a hidden one later, attach it again without `--hidden`.

```
codescout box system/recipes add --kind recipe --title "<the question>" --reads usage-db \
  --last_run YYYY-MM-DD --attach <script> --text body - <<'EOF'
...
EOF
```

## Statuses

- `open`: runs and answers.
- `stale`: the code or the data it reads has changed; run it and fix it before you trust it.
- `dropped`: no longer worth keeping; the reason says why.
