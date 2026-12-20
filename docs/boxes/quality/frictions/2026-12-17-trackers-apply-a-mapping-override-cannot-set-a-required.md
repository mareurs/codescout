---
kind: entry
status: fixing
title: 'trackers apply: a mapping override cannot set a required field of the target, and code_mentions lists archived files under the source folder'
created: 2026-12-17
entry_kind: friction
friction_kind: missing-capability
log:
- '2026-12-17 inbox created codescout:78097162-73de-476e-a755-9f9701f3d706'
- '2026-12-20 inbox -> fixing codescout:agy:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
session: 78097162-73de-476e-a755-9f9701f3d706
severity: low
status_since: 2026-12-20
tool: codescout trackers
---

**What happened (migrating docs/issues/ into quality/bugs, llm-proxy, 2026-12-17):**
1. `quality/bugs` requires `severity`. A mapping `[overrides."<stem>"]` accepts only `status`, `created`, `closed`, `revisit_by` and `slug`; `fields = {severity = "med"}` was refused ("unknown field `fields`"). The skill's section "A bug folder" does not say how a required field of the target gets its value.
2. `apply` refused with "code mention <file> has no class in code_mentions" for 6 files. They cite other files under `docs/issues/archive/` or the folder in general (for example `docs/issues/archive/2026-08-27-harness-driven…md`), not the 2 sources being moved, so the mentions were not about the move.

**What I did:** applied without the field, set `severity` with `codescout box quality/bugs edit <entry> '{"fields":{"severity":…}}'` before `check`, and classed the 6 files `comment`.

**Wanted:** an override (or a `[target.fields]` default) for a required target field; and `code_mentions` limited to files that cite a source path, not a path under the same folder prefix.

## Now

Fixed on branch `fix/triage-wave-c` in commit `e72968fcc` (landing on `experiments`): added optional `fields` maps on `Target` (defaults) and `Override` (per-record) validated against `CollectionSchema` while keeping `deny_unknown_fields`, and stopped inserting the bare folder basename into `needles` for `kind = "files"` so archived siblings under the same folder prefix are no longer flagged as `code_mentions`. Verified on `598d79332`: `cargo test --lib` (`cli::boxes::write::tests::supersede`, `a_supersede_records`, `librarian::tracker_migration`, `cli::trackers`: 235 passed, 0 failed), `cargo clippy --lib --bins --tests -- -D warnings` (0 warnings). Pending rebuild and `scripts/friction-probe.py` re-measurement for `fixed-verified`.
