---
kind: entry
status: dropped
title: 'The note "L-B2 is blocked until identity Plan C exists" named the wrong plan: the key-addressed tools need Plan E'
closed: 2026-12-17
created: 2026-11-14
entry_kind: friction
log:
- '2026-12-17 open -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-3 — The note "L-B2 is blocked until identity Plan C exists" named the wrong plan: the key-addressed tools need Plan E

**Valid:** dated 2026-11-14

**Observed:** The parked-items memory said Plan L-B2 (the lifecycle tools) was blocked until identity Plan C exists. Plan C1 has landed (`7db510676`, in `experiments`). I read the code and the identity spec before planning L-B2:

- Every `doc` action takes a 16-hex `id` (`get.rs`, `update.rs`, `mv.rs` and the others each name `id="<16-hex>"` in their arg hint). None takes a key.
- The L-B2 tools in the lifecycle spec (§ Tools) address a collection by key, and the identity spec forbids a hex id in tool output.
- The identity spec's plan order puts "the read and write flip, `doc(move)` as a rename" in Plan E, not in C. The C1 execution-state doc lists N-5: `doc(move)` on a stem rename leaves `[[oldkey]]` cites stale.
- C1 does give the lifecycle layer a safe base for writes: dual-write of entries and cites, the CLI write lock, and `rekey_prefix` that refuses grammar citers.

**Expected:** that the end of Plan C unblocks all of L-B2.

**Cost:** I nearly planned L-B2 against an interface that does not exist. An L-B2 built on hex ids would need re-addressing at Plan E.

**Rests on:** the arg hints in `src/librarian/tools/*.rs`, the identity spec's "Plan order" paragraph and the C1 execution-state doc, all read on 2026-11-14.

**Fix:** correct the memory. The decision on how to sequence L-B2 against Plan E goes to the operator.

**Follow-up (2026-11-14):** the addressing-free write rules now exist as pure library functions in `src/librarian/lifecycle/write.rs` (merged, spec `0904b912ffaffdf6`). Only the wiring to `doc` waits on Plan E. The open design inputs for L-B2 are in that spec's § Open for the L-B2 plan.

**Follow-up 2 (2026-11-14):** tools part 1 is built on the id-addressed `doc` tools (spec `afc72d5722d1d601`, plan `67870a11f0ed7a0e`, landed on `integration/identity-lifecycle-20261114` at `18e0ad3c2`, not on `experiments`): `doc(create)` for an entry and a collection, `doc(update)` on an entry, `doc(get)` table on a readme. The key-addressed form and `doc(move)` as a key rename still wait on Plan E. See [[knowledge-log-tracker-organization-session-log:F-4]], [[knowledge-log-tracker-organization-session-log:F-5]] and [[knowledge-log-tracker-organization-session-log:W-5]] for what the build taught.

**Index row:** | F-3 | 2026-11-14 | med | stale-claim | open | **"L-B2 is blocked until identity Plan C exists" named the wrong plan** — the key-addressed tools need the Plan E flip; every doc action still takes a 16-hex id |

## Closed

Swept 2026-12-17 (D16). The plan layout it names (catalog, 16-hex id) is gone; doc get takes a key now, and the memory it says to correct no longer exists.
