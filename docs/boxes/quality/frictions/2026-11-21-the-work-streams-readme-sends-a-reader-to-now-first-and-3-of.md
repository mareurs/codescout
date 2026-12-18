---
kind: entry
status: not-a-friction
title: The work-streams readme sends a reader to `## Now` first, and 3 of the 4 entries have no `## Now`
tags:
- hooks
closed: 2026-12-18
created: 2026-11-21
entry_kind: friction
friction_kind: wrong-guidance
log:
- '2026-11-21 inbox created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-12-18 inbox -> not-a-friction codescout:53442150-b8fe-42da-8e11-5db8672645c2'
session: 150acfa9-7af0-461a-b307-7948c276939a
severity: low
status_since: 2026-12-18
tool: box
---

**Observed 2026-11-21, session 150acfa9 (surface audit).**

**The guidance, from `codescout box work-streams`:** "A reader who comes back after a compaction reads the entry of the stream first", and "`## Now`: what is true at this moment and what comes next".

**Calls:** 4 parallel `read_file(path="docs/trackers/streams/work-streams/<entry>.md", heading="## Now")`.

**Result:** 1 hit (`2026-11-20-box-pattern-for-trackers`) and 3 `error: heading '## Now' not found` (`2026-11-20-lifecycle-line`, `2026-11-20-session-channel`, `2026-11-20-collection-hot-view`). The one `## Now` that exists says the sections above it are a memory topic "unchanged", and that some open items "are older than this paragraph".

**Recovery:** 3 more calls, one per entry, with `headings=[…]` chosen from the `available headings:` list in each error. The error text made each recovery exact. The friction is in the collection, not in `read_file`.

**What the current state of a stream costs to read:** the nearest sections are named differently in each entry (`## Open, in order`, `## Next`, `## Where it is`). In `lifecycle-line` the newest state is the last `UPDATE` paragraph inside `## Where the code is`, after three older ones, and its `## Open, in order` list still carries item 4 with a state from 2026-11-15.

**Which admission rule:** the guidance is wrong for 3 of 4 entries, and the reader needs 2 calls per stream.

**Wanted:** `codescout box work-streams check` reports an open entry with no `## Now`, or the migration from the `<name>-state` memory topics writes one. The readme says `memory(action="now")` adds the section when it is missing; nobody ran it for these 3.

**Verified after filing (2026-11-21):** `codescout box work-streams check` prints `no findings.` and exits 0 with these 3 entries as they are. So no check reports an open stream entry with no `## Now` today.

## Now

On 2026-12-09, `codescout box runtime/work-streams list --status open --json` returned six entries. Calling `show --json` for each found three without `Now`: collection hot view, lifecycle line, and session channel. Filled those three handoffs with dated Git and live CLI evidence. Repeating the same commands returned `section: "Now"` and nonempty text for all six open entries. This checks the current collection and leaves the entry in the inbox pending measurement of live recovery.

## Closed

Triage 2026-12-18: the work-streams readme no longer promises a ## Now section (readme.md:26-28: keep these when the stream has them), and read_file lists the headings, so recovery is one exact call.
