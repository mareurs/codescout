---
kind: entry
status: done
title: Merging a PR that touches a ledger leaves the local id allocator stale, and it mints a colliding id
closed: 2026-12-17
created: 2026-09-15
entry_kind: friction
log:
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-5 — Merging a PR that touches a ledger leaves the local id allocator stale, and it mints a colliding id

**Valid:** dated 2026-09-15

**Observed:** 2026-09-15, immediately after merging PR #20 (which added `W-2` to **this ledger**) into `origin/experiments`. Preparing to append a `W` entry here, `doc(action="get")` reported `entry_high_water_W: 1`. Verified at the bytes:

| | local working tree | `origin/experiments` |
|---|---|---|
| `entry_high_water_W` | **1** | **2** |
| `W-` index rows | 1 | 2 |

The local checkout was 5 commits behind origin (`8c217e1a..17c9a338`, derived at that instant) and carried peers' uncommitted work, so it had not taken the merge. `append_entry` allocates from the **local** file — `max(frontmatter high-water, body max + 1)` — so a `W` append at that moment would have minted **`W-2` a second time**, colliding with the entry already merged.

**Why it is this corpus's recurring shape:** the allocator would have returned a *plausible id, not an error*. Two `## W-2 — …` sections are both valid markdown; `link_scan` would bind the token to two definers and report Ambiguous; nothing fires at write time. The condition is invisible from inside the allocator, which is reading its file correctly — the file is simply older than the fact.

**The trigger is SUCCESS, which is what makes it easy to walk into.** Merging the PR is what desynchronised the allocator from its own ledger. The riskiest moment to append to a ledger is right after landing a change that touched it — precisely when a session is most likely to be writing up that work. Nothing in the merge path, the ledger, or `append_entry` notes the staleness.

**Detected only because the scout read the high-water mark before appending** rather than after. Had the `W` been written first and verified after, the collision would have been durable and would have surfaced as an Ambiguous citation later, far from its cause.

**Scope, stated rather than assumed:** `F` was unaffected here — both sides sat at 2, so `F-3` was safe either way, and [[knowledge-log-embedder-stack-ops-session-log:F-3]]/[[knowledge-log-embedder-stack-ops-session-log:F-4]]/[[knowledge-log-embedder-stack-ops-session-log:F-5]] were written on that basis. This is not a property of `F`; it is a coincidence of this ledger's two namespaces advancing independently. A merge touching the `F` half would poison `F` identically.

**Narrowest seam for a mechanism:** `append_entry` already knows the artifact's path and the repo. Comparing the ledger's blob against its upstream counterpart (or simply refusing when `git rev-list --count HEAD..@{upstream} -- <ledger path>` is non-zero) would turn a silent collision into a refusal naming the pull that clears it. Cheaper alternative with no git dependency: have the merge path mark touched ledgers stale in the catalog.

**Status:** open. The `W` entry this scout was written for is deliberately **unwritten** and held until the local checkout is reconciled — reconciling a shared tree carrying peers' live edits is not a call this session should make unilaterally.

**Index row:** | F-5 | 2026-09-15 | high | ledger-integrity | open | Merging a ledger-touching PR leaves the local id allocator stale, so the next append mints a colliding id rather than erroring |

## Closed

Swept 2026-12-17 (D16). The pre-push guard (scripts/pre-push-foreign-session-guard.sh:395-430) names duplicate ## PREFIX-N headings. The allocator is still file-local (src/librarian/entry_alloc.rs:1-12); the rest stays tracked in the archived bug that is mitigated.
