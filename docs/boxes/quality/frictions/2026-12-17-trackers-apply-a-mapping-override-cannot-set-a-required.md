---
kind: entry
status: inbox
title: 'trackers apply: a mapping override cannot set a required field of the target, and code_mentions lists archived files under the source folder'
created: 2026-12-17
entry_kind: friction
friction_kind: missing-capability
log:
- '2026-12-17 inbox created codescout:78097162-73de-476e-a755-9f9701f3d706'
session: 78097162-73de-476e-a755-9f9701f3d706
severity: low
status_since: 2026-12-17
tool: codescout trackers
---

**What happened (migrating docs/issues/ into quality/bugs, llm-proxy, 2026-12-17):**
1. `quality/bugs` requires `severity`. A mapping `[overrides."<stem>"]` accepts only `status`, `created`, `closed`, `revisit_by` and `slug`; `fields = {severity = "med"}` was refused ("unknown field `fields`"). The skill's section "A bug folder" does not say how a required field of the target gets its value.
2. `apply` refused with "code mention <file> has no class in code_mentions" for 6 files. They cite other files under `docs/issues/archive/` or the folder in general (for example `docs/issues/archive/2026-08-27-harness-driven…md`), not the 2 sources being moved, so the mentions were not about the move.

**What I did:** applied without the field, set `severity` with `codescout box quality/bugs edit <entry> '{"fields":{"severity":…}}'` before `check`, and classed the 6 files `comment`.

**Wanted:** an override (or a `[target.fields]` default) for a required target field; and `code_mentions` limited to files that cite a source path, not a path under the same folder prefix.
