---
kind: entry
status: done
title: A plan scout of the entry write path found two things the approved box spec did not say
closed: 2026-11-17
created: 2026-11-17
entry_kind: win
status_since: 2026-11-17
archived: 2026-12-01
---

## W-7 — A plan scout of the entry write path found two things the approved box spec did not say

**Valid:** dated 2026-11-17

**Pattern:** before the plan for the entry log (spec `docs/superpowers/specs/2026-11-17-box-pattern-design.md` § 7) was written, the session read `parse_entry`, `render_entry`, `new_entry`, `update_entry`, `apply_status`, both production callers (`src/librarian/tools/create_lifecycle.rs` `entry_mode`, `src/librarian/tools/lifecycle_update.rs` `entry_update`) and the existing tests in `src/librarian/lifecycle/write/tests.rs`.

**Found:**

1. The spec says "one item each time `status_since` is set". `apply_status` sets `status_since` on every call, including a re-confirmation on the same day. Read literally, two re-confirmations on one day by one session append two equal items, and an update that changes nothing is then no longer refused as empty. The plan adds the rule "an item equal to the last item is not appended".
2. The test `rewriting_the_same_status_advances_status_since` compares the whole `EntryMeta` with a struct update (`EntryMeta { status_since: d1(), ..b }`). A `log` field in `EntryMeta` makes it red. The plan changes that test in the commit that adds the field, as the shared-checkout rule for a gate and the change that falsifies it requires.

**Counterfactual:** an implementer subagent would have met a red pre-existing test with no instruction (one retry or an edited assertion with no ruling), and the duplicate-item behaviour would have shipped, because no test in the spec's list expresses a same-day re-confirmation.

**Not established:** that `rewrite_frontmatter_normalizing` keeps a list under `extra` byte-stable on the generic body path. The plan pins it with a test; it was not run.

**Index row:** | W-7 | 2026-11-17 | med | read the write path, its two callers and its tests before writing a plan against an approved spec | a red pre-existing test with no ruling, and duplicate log items on a same-day re-confirmation | validated |
