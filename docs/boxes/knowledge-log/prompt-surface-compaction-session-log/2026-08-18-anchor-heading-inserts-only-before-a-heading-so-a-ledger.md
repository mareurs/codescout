---
kind: entry
status: promoted
title: '`anchor_heading` inserts only *before* a heading, so a ledger that appends at the end cannot use the server-writes path'
closed: 2026-12-17
created: 2026-08-18
entry_kind: friction
log:
- '2026-12-17 open -> promoted codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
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

## Closed

**Promoted to:** [[2026-12-17-anchor-heading-inserts-only-before-a-heading-so-a-ledger]]
