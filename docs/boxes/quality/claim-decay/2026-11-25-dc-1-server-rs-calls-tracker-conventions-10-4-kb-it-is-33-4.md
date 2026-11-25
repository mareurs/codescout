---
kind: entry
status: fixed-once
title: 'DC-1: `server.rs` calls tracker-conventions "10.4 KB"; it is 33.4 KB, and the claim was exact the day it was written'
created: 2026-11-25
entry_kind: claim
log:
- '2026-11-25 fixed-once created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** DC-1
**Date:** 2026-08-26
**Title:** server.rs calls tracker-conventions "10.4 KB"; it is 33.4 KB and was accurate the day it was written
**Site:** src/server.rs:5245 (this entry originally recorded :5184 — the pointer decayed alongside the claim it points at); ALSO src/librarian/adapter.rs:197, a second site the entry did not name at filing
**Decay kind:** measured-value-drift
**Surface:** code-comment
**Repair trigger:** none
**Automatable:** yes
**Found by:** recon-scout
**Cost:** low
**Status:** fixed-once
**Asserted:** 10.4 KB
**Actual:** 35492 bytes (34.7 KB) at 2026-08-27 — grew a further 2090 B in the day AFTER this entry was filed, partly from the filer's own guide edit
**Magnitude:** 3.4x in 11 days (10377 B first written -> 35492 B). The sibling figure in the SAME sentence at adapter.rs read 19.9 KB against a real 20545 B — accurate to 1%. Two figures, one sentence, 242% and 1% wrong, with nothing to tell a reader which was which.
**Detectable by:** Repaired by removal, not by a guard, and the two sites differ. src/server.rs carried the number in a test doc comment where it did no work — DELETED, so that site has no decay surface left at all and cannot recur. src/librarian/adapter.rs needs the magnitude, so it now states the durable RELATION (the two largest guides, by a wide margin) with a dated snapshot beside it; that one can still drift, but visibly. A comment-parsing test asserting every KB figure against topic_body(topic).len() was considered and DECLINED: it would guard a single dated figure at the cost of a fragile parser that itself becomes something to maintain.
**First written:** 73ccb495 (2026-08-16), when the guide measured 10377 bytes

## DC-1 — `server.rs` calls tracker-conventions "10.4 KB"; it is 33.4 KB, and the claim was exact the day it was written

**Site:** `src/server.rs:5184` — a doc comment on `an_artifact_call_naming_a_tracker_path_delivers_the_tracker_guide`.

**Asserted:** `` `tracker-conventions` (10.4 KB: frontmatter, the status vocabulary, archive-through-the-catalog) ``

**Actual:** 33,402 bytes at HEAD; 34,288 with the pending guide edit. **3.2× drift in 10 days.**

**The point of this entry.** Measured at `73ccb495` (2026-08-16), the commit that wrote
the comment: the guide was **10,377 bytes** — *exactly* 10.4 KB. The author measured
correctly. There is no carelessness to find here, which is precisely why it belongs in
this ledger and not in a friction log: the claim was true, the substrate moved, and no
event exists that would ever tell anyone.

**Repair trigger:** `none`. Nothing fires when a guide's body grows. `include_str!`
means the size is fixed at build time, so not even a runtime assertion would notice; the
comment and the file it describes are coupled only by a human having read both.

**Detectable by:** a test asserting any KB/byte figure written beside a guide topic name
against `topic_body(topic).len()`. Cheaper and probably better: **delete the number.** It
is decoration in a doc comment — nothing reads it, and a figure with no consumer is a
liability that pays no rent.

**Found by:** recon-scout, incidentally — checking whether a pending guide edit would
invalidate a size claim before making it.

**Valid:** dated 2026-08-26

The byte counts are true of `73ccb495` and HEAD respectively; both were measured with
`git show <ref>:<path> | wc -c` this session.

**Rests on:** `topic_body` returning the whole file via `include_str!`
(`src/prompts/mod.rs:505`), so the delivered guide body and the file size are the same
number.



### Update 2026-08-27 — repaired, plus three things this entry got wrong about itself

**Repaired.** Two sites, two different repairs, because the number does different work in
each:

- **`src/server.rs`** — the figure sat in a test doc comment listing what the guide
  covers. It did no work there, so it was **deleted**. That site now has no decay surface
  at all; this is the entry's own first recommendation (*"delete the number"*), taken.
- **`src/librarian/adapter.rs`** — here the magnitude *is* the point (it explains the
  byte tension `BL-25` records), so deletion would gut the comment. It now states the
  durable **relation** — the two largest guides in the corpus, by a wide margin — with a
  **dated** snapshot beside it. The relation survives growth; the figure is honest about
  being an instant.

**A test was considered and declined.** The obvious guard is a test parsing every `N KB`
figure near a guide topic name and checking it against `topic_body(topic).len()`. Declined:
it would guard a single dated figure at the cost of a fragile comment parser that itself
becomes something to maintain. Deleting one site and dating the other costs nothing and
leaves less to go wrong. Recorded as a decision, not an oversight.

**Three ways this entry decayed while sitting in a decay ledger** — which is the most
useful thing it produced:

1. **The figure moved again.** 33,402 → **35,492 bytes** in the day *after* filing — a
   further 2,090 B, part of it from the filer's own edit to that same guide. Against the
   10,377 B the comment was written from, the drift is now **3.4× in 11 days**, not 3.2×
   in 10.
2. **The `Site:` pointer decayed.** This entry recorded `src/server.rs:5184`; the line
   was **5245** a day later. A line number is a measured value about a substrate that
   changes — it is a member of the very class this entry describes, and it went stale
   inside the record of that class.
3. **It named one site when there were two.** `src/librarian/adapter.rs:197` carried the
   same stale `10.4 KB`, unrecorded. Same lesson as `bug-fix-session-log:F-69`: when a
   scout finds a defect *class*, enumerate it across the corpus before writing the entry —
   one `git grep` would have found both.

**And the observation worth carrying forward.** The `adapter.rs` sentence held **two**
figures: `10.4 KB` (242% wrong) and `19.9 KB` (against a real 20,545 B — **accurate to
1%**). Two claims, one sentence, written the same day by the same author, and nothing
distinguishes the rotten one from the sound one to a reader. Age is not the discriminator
and neither is authorship; only re-measurement is. That is the argument for dating figures
rather than trusting them.

The heading above still reads *"it is 33.4 KB"*. Left as written, deliberately — it was
true at filing, and this ledger's whole thesis is that such claims are not errors. This
block is the correction.

#### Watch item — four more sites, currently accurate, deliberately not swept

The repair grep (`git grep '10\.4 KB\|19\.9 KB' -- src/`) found the `19.9 KB` figure for
`librarian.md` in **four further places**, none of them recorded when this entry was
filed:

- `src/prompts/README.md:25` — *"`librarian` alone is 19.9 KB"*
- `src/prompts/mod.rs:449` — same sentence, in a doc comment
- `src/prompts/mod.rs:457` and `:459` — inside a **`PULL_ONLY_GUIDE_TOPICS` reason
  string**, which is user-facing text rather than a comment

**Left alone on purpose.** `librarian.md` measures **20,545 B** today — the claim is
accurate to **1%**, so there is nothing to repair, and dating four currently-true figures
would be churn. They are recorded here because they are the same *class*: undated absolute
byte counts about a file that grows, with no consumer that would fail. If `librarian.md`
ever grows the way `tracker-conventions.md` did, all four rot at once and in silence — and
the `mod.rs:457` pair is the one that matters, because a reason string is read by an agent,
not only by a maintainer.

This is the **third** time this single entry has under-enumerated its own class: one site
became two, and two became six. That is not a criticism of the filing — it is the measured
rate at which a `git grep` beats a scout's memory, and the argument for running the class
sweep *before* writing the entry rather than after (`bug-fix-session-log:F-69`).


**Valid:** dated 2026-08-27
