---
kind: entry
status: dropped
title: 'Tracker lifecycle: Parked, not in any plan yet'
closed: 2026-12-13
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-13
---

- A `Finding::subject()` accessor would help the doctor (L-B2 part 2).
- `portable_reason` strips the root with a literal `/` (Windows, symlinked root): display only.
- `Promoted  from` (double space) counts as forward; label vocabulary belongs to the builder.
- Lifecycle tools part 1 is built (section above). The tools that address a collection by key and `doc(move)` as a key rename wait for identity Plan E: every `doc` action still takes a 16-hex `id` (F-3 in the session log); per the operator (2026-11-14) a note on a shared document stays a catalog row until the entry-document tool exists. C1, C2 and C3 landed; D was being built (feat/cutover-tool-20261114); E was not planned. On 2026-11-27 `src/librarian/cutover/` is in the tree and a branch `integration/identity-e4-e8-20261117` exists; whether E is done was not checked.
- Plan L-E (migration): `statements::parse_rests_on` should read through `relations()`; `is_bold_field_label` was duplicated in `relations.rs` and `statements.rs` (only `statements.rs` defines it now); the loose file `docs/trackers/temp/artifact-identity-refactor.md` must move to `temp/artifact-identity-refactor/readme.md`; legacy `[[collection:R-91]]` citations: the identity session agreed its cutover rewrite emits `[[entry-key]]` for tokens that become entries.
- `table::render_markdown` escaping edge cases (title `\[a](b)` makes a working link; `\|` loses its backslash) matter only if a table is written to a file; bare tokens like `R-91` in a title still parse as `Reference::Bare`.
- No default `review_every` exists; writer collections should use `key_style: name`.
- `tests/worktree-remove.sh`: a failed exit assertion prints `want` and `got` but not `$ERR`. Bug `3c919d925fa383fe` (one red gate run, cause not established) would have been diagnosable with it. Not applied.

**Part of:** [[tracker-lifecycle-what-is-built-and-what-is-parked-updated]]

## Closed

Archived 2026-12-14 at the operator's word. A build log of the tracker lifecycle plans of 2026-11-11 to 2026-11-14; the code it describes is in src/librarian/lifecycle/ (checked: CHECK_NAMES and the write functions match). Its unfiled open defects and parked items are copied to runtime/residuals, entry 2026-12-13-lifecycle-code-open-defects-and-parked-items-copied-from-an.
