---
kind: entry
status: open
title: 'Deferred minors of the split-add fix (08a0b406e, 7135b4653): test gaps, a day-blind key check, wording'
created: 2026-11-25
entry_kind: residual
log:
- '2026-11-25 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
status_since: 2026-11-25
---

**What is open.** The task and fix reviews of the split-add fix (plan `docs/superpowers/plans/2026-11-25-split-add-validates-before-it-writes.md`) left these Minor findings, none of which blocks it. The code is `file_split` in `src/memory/intent/boxes.rs`.

- **Loose boundary test.** `body.trim().len() <= 200` in the success half of the boundary test tolerates a child of 201 B. A drift of `PART_OF_FIXED` (20 B) from the `format!` literal that `rewrite_entry` appends is not caught. Use `body.strip_prefix('\n').unwrap().len() == 200`.
- **Mutation gaps (by reading).** The two-keys test misses deleting the slug clause of the live search; the live-entry test misses deleting its `normalise` half.
- **Day-blind key check.** A section or an index title whose slug equals a live entry of an EARLIER day is refused, though its key would not collide; the same add under the cap passes (`file_entry_in` compares `normalise` only). The exact check compares the would-be key with the file stem of each live entry's path (it also covers an entry whose title was edited after filing).
- **Dead arm.** The `normalise` arm of the new live check for the index title never fires: `file_entry_in` refuses a `normalise`-equal live entry before `file_split` runs.
- **Name-style boxes.** In a `key_style: name` box, `## Readme` (`ReservedName`), a 16-hex heading (`HexShaped`) and a title with a newline still fail after the earlier children are written. No test covers a name-style box. A section whose key equals a terminal entry's key of the same day fails the same way.
- **Wording.** The room refusal has two "and"s, and N counts the trailing newline while M does not. The clash refusal lists three possible holders where the code knows which one. Each check returns on the first problem, so a body with two kinds of problem takes two turns.
- **`after_writes`.** When the first child fails, the text says "wrote nothing" and the hint says "the written entries are in the working tree".
- **Doc comment** of `file_split` is ragged after the reflow.

**Where it came from.** The Opus task review (`af73c6b3790237612`) and the scoped re-review (`a96ba0fc452d7f4d7`) of 2026-11-25; the report of the phase B review is `docs/research/data/2026-11-25-phase-b-review/2026-11-25-phase-b-review.md`.

**What would close it.** One small change that takes the first three bullets (a would-be key comparison, a strict boundary test), or a ruling that the rest stay as they are.
