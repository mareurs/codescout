---
kind: entry
status: in-force
title: 'Tracker lifecycle: Open design inputs for the L-B2 plan (from the write-core final review)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- I-1 (closed by tools part 1: `update_entry` is the one combined update), I-2 (closed: a past `revisit_by` is refused), I-3 (closed: `valid`, `tags`, `title` are settable; `entry_kind` stays fixed), M-4 and M-5 (closed: problem texts name the remedy; a blank body is the template). Still open: M-6 tags normalisation on create (see Open defects), M-7 reopening an archived entry gives `NonTerminalArchived` (the remedy text for an archived collection is a Minor above).
- Cosmetic, not fixed: `NewEntry` has no `Debug`, `set_date` should be private, the lifecycle `mod.rs` doc does not mention writing, `write/tests.rs` is long (split along its section markers if more tests arrive).
- Rules held by the core: Call A (`change_fields` may delete a stray key the document carries, refuses one it does not); Call B (`change_status` stays strict about a stray key).

**Part of:** [[tracker-lifecycle-what-is-built-and-what-is-parked-updated]]
