---
kind: entry
status: wontfix
title: '`anchor_heading` inserts only *before* a heading, so a ledger that appends at the end cannot use the server-writes path'
closed: 2026-12-18
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-18 open -> wontfix codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: med
status_since: 2026-12-18
---

## F-4 — `anchor_heading` inserts only *before* a heading, so a ledger that appends at the end cannot use the server-writes path

**Observed:** 2026-08-18, pre-registering [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] into
`docs/trackers/prompt-hamsa-audit-log.md` — the same ledger [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]] went into, using the
`title` + `body` + `anchor_heading` path shipped in `01194e21` (the [[knowledge-log-prompt-surface-compaction-session-log:F-1]] fix).

**Expected:** the server writes the `## A-27 — <title>` section itself, which is the
whole point of that path — a hand-written heading missing its dash-and-title defines
no token under `link_scan`, so every citation of the entry dangles.

**Got:** no usable anchor. `anchor_heading` inserts the new section **before** the named
heading (`append_entry.rs:23`), and `## A-26 — …` is the *last* heading in the file
(line 594 of 701; `awk 'NR>594 && /^#{1,4} /'` returns nothing). An append-only ledger
with no trailing section has nothing after the insertion point to name.

**Probable cause:** not a defect in the safety reasoning — `append_entry.rs:106-110`
refuses to infer placement on purpose, citing
`docs/adrs/2026-07-10-repair-and-continue-input-handling.md (deleted; git log --all -- docs/adrs/2026-07-10-repair-and-continue-input-handling.md finds it)` ("a write accepts an
explicit target and never infers one"). The gap is that *append at end* is an
**explicit** target too, and the API has no way to say it. The trio-or-nothing guard
then makes the path all-or-nothing rather than degrading.

**Workaround:** the two-step path — `append_entry` with `entry_collection` only (row +
id + high-water mark), then `artifact(action="update", patch={body_edits: [{heading:
"## A-26 — …", action: "insert_after", content: "## A-27 — …"}]})`. This is what [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]]
itself used, and what [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] used. It works, but it hand-writes the heading, which is
exactly the failure mode [[knowledge-log-prompt-surface-compaction-session-log:F-1]]'s fix existed to remove.

**Severity:** med — the safe path is unavailable on precisely the ledger shape that
needs it most (append-only, no trailing template). `prompt-hamsa-audit-log.md` has 26
entries and no trailing section; `prompt-surface-compaction-session-log.md` has
`## Template for new entries` and is therefore fine, which is why [[knowledge-log-prompt-surface-compaction-session-log:F-1]]'s fix verified
green against one ledger and not the other.

**Status:** open

**Fix idea / Pointer:** accept an explicit end-of-body sentinel rather than inferring —
e.g. `anchor_heading: "$end"`, or a sibling `anchor_position: "end"` — so placement
stays caller-stated and the ADR's law is honoured. Cheaper alternative with no schema
cost: none, since the trio guard is what forces the anchor. Note the schema line
already spends 466 characters on this field, so a sentinel is documentable in ~40 more.
Contrast [[F-1]], which shipped this path.

**Index row:** | F-4 | 2026-08-18 | med | librarian-api | open | `anchor_heading` inserts only *before* a heading, so a ledger that appends at the end cannot use the server-writes path |

**Promoted from:** [[2026-08-18-anchor-heading-inserts-only-before-a-heading-so-a-ledger]]

## Closed

Not built, on measured disuse (2026-12-18, HEAD e08935f22). The defect is real in the code: `anchor_heading` (`src/librarian/tools/append_entry.rs`) inserts the new section before the named heading and has no way to say "at the end". But the path is dead. `usage.db` holds 43 `doc` calls with `action: append_entry` and an `anchor_heading` key: 32 as `call:doc`, 11 as `doc`, all in 2026-11, the last on 2026-11-24, the day after the one-tracker-model design (2026-11-23). In 2026-12 there are 9 `append_entry` calls and none carries `anchor_heading`. Both ledgers the entry names (`docs/trackers/prompt-hamsa-audit-log.md`, `docs/trackers/prompt-surface-compaction-session-log.md`) are gone as flat files; a box keeps one file per entry, so there is no "end of the ledger" to append at. A sentinel (`anchor_heading: "$end"`) would add a schema value and about 40 characters of tool text to a path nobody calls, which costs laws A and D of the iron law for no caller.

Reopen if: a flat ledger with prose sections is written through `append_entry` again, or a caller meets the refusal that asks for `title`, `body` and `anchor_heading` together on a ledger with no trailing heading. The workaround stays the two-step path in the Workaround section. Not checked: the 13 flat files still in `docs/trackers/` for a ledger that would need this.
