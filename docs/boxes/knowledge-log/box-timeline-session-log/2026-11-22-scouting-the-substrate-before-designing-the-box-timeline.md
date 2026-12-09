---
kind: entry
status: validated
title: Scouting the substrate before designing the box timeline found that librarian events on a box entry never reach a committed file
closed: 2026-11-22
created: 2026-11-22
entry_kind: win
status_since: 2026-11-22
archived: 2026-11-28
---

## W-1 — Scouting the substrate before designing the box timeline found that librarian events on a box entry never reach a committed file

**Observed:** 2026-11-22, brainstorming a "timeline" for boxes, built on events, at the operator's request.

**Pattern:** before proposing an event store for boxes, read the event store that exists (`src/librarian/tools/event_create.rs`, `src/librarian/catalog/event_text.rs`, `src/librarian/tools/state_at.rs`, `src/librarian/freshness.rs`) and the box record rules (`docs/superpowers/specs/2026-11-17-box-pattern-design.md` § 7).

**Counterfactual:** the obvious design reuses `event_create` (`note`, `superseded_by`) per entry. The test `a_flagged_ledger_or_entry_document_gets_no_text` pins that an event on a document with `entry_kind` gets no text twin: the event is only a catalog row, and the catalog is machine-local and git-ignored. Box spec § 7 says "the file is the record, a commit is transport". A timeline on those events would be lost on a fresh clone and invisible to peers. `doc(link, rel=supersedes)` also refuses a lifecycle entry (`src/librarian/tools/link.rs:196`), so the second obvious path is closed too.

**Confirming data points:**

- `freshness::compute` returns `Superseded` only when the latest event is `superseded_by`; any later event hides the supersession. Same code on `integration/identity-e4-e8-20261117`.
- `replay_state_at` seeds the frontmatter from the current artifact row, so a past state shows today's value for a field no event patched.
- No tracker under `docs/trackers/` holds a `**Supersedes:**` line, although the horizon readme defines it.
- 7 entries have `entry_kind: decision`, all `status: open`; later facts are appended as dated body paragraphs, which the entry `log` does not record.

**Impact:** high

**Promote-when:** the box timeline design doc cites this entry as the reason it keeps its record in committed files.

**Status:** validated

**Valid:** dated 2026-11-22

**Rests on:** box pattern spec § 7, "the file is the record, a commit is transport".

---

**Index row:** | W-1 | 2026-11-22 | high | scout-substrate-before-design | an event-based timeline built on `event_create` would keep box decisions only in the machine-local catalog | validated |
