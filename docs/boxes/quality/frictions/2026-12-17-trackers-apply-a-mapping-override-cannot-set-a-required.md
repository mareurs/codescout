---
kind: entry
status: fixed-verified
title: 'trackers apply: a mapping override cannot set a required field of the target, and code_mentions lists archived files under the source folder'
closed: 2026-12-20
created: 2026-12-17
entry_kind: friction
friction_kind: missing-capability
log:
- '2026-12-17 inbox created codescout:78097162-73de-476e-a755-9f9701f3d706'
- '2026-12-20 inbox -> fixing codescout:agy:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
- '2026-12-20 fixing -> fixed-verified codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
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

## Closed

Replayed 2026-12-21 on the build of `e963dc7d9` (fix 4b8eb9fc4, an ancestor of HEAD) in throwaway repositories. (1) A mapping with `[target] fields = { severity = "med" }` for a collection whose schema requires `severity` applied cleanly and the migrated entry carries `severity: med`; a mapping with `[overrides."F-1"] fields = { severity = "high" }` gave `severity: high`. (2) `codescout trackers inventory --kind files docs/issues` on a folder with `bug-1.md` and `archive/old-bug.md`, and two scripts that cite one each, lists only the script that cites `bug-1.md` under code mentions; the script that cites the archived sibling is no longer listed. Residual: none; the replay of the `check` step after the apply was not run (no root ledger in the throwaway repository).
