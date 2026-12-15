---
kind: entry
status: fixed-verified
title: 'box edit: a repeated --old/--new pair is accepted and only the last pair is applied'
closed: 2026-12-15
created: 2026-12-13
entry_kind: friction
friction_kind: missing-capability
log:
- '2026-12-13 inbox created codescout:d79c9daa-94c7-4919-a6c9-075796fde5fe'
- '2026-12-15 inbox -> fixed-verified codescout:83b5217b-1abc-4949-81c7-2d2c5fed9f4c'
session: d79c9daa-94c7-4919-a6c9-075796fde5fe
severity: low
status_since: 2026-12-15
tool: codescout box edit
---

**What happened:** `codescout box <box>/<collection> edit <entry> --old A --new B --old C --new D` applies only the last pair (C to D). The first pair is dropped. The only sign is two lines on stderr: "note: `--old` was given twice; used the last, ..." and the same for `--new`. A caller that reads only the exit code and the printed git line believes both edits landed. A subagent did this on 2026-12-13, committed the half-applied entry and reported the job done. A later read of the entries found the first citations unchanged.

**Reproduce:** in a repository with a box entry that holds the two strings `**When:**` and `**Holds:**`, run `codescout box <box>/<collection> edit <entry> --old '**When:**' --new '**When (A):**' --old '**Holds:**' --new '**Holds (B):**'`. Only `**Holds (B):**` lands. Checked 2026-12-13 on codescout 0.15.0.

**Why it costs:** the edit commits nothing and prints a commit line, so the half edit goes into git unless the caller diffs it. The `edit_file` tool already takes an `edits[]` batch, so callers expect the same here.

**Options:** (a) accept repeated `--old/--new` pairs and apply them atomically in order, as `edit_file` does; (b) refuse a repeated flag with exit 2 and write nothing, so a wrong call cannot succeed; (c) keep the note but also print it on stdout next to the git line. (b) is the smallest change; (a) matches the other edit tool.

## Closed

Fixed on experiments (a39c731c8): a repeated --old/--new pair applies in order, all or none; different counts refuse.
