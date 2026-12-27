---
kind: entry
status: proposed
title: 'S2 experiment: anchored box entries arrive at the edit'
confidence: med
created: 2026-12-21
entry_kind: proposal
log:
- '2026-12-21 proposed created codescout:agy:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
revisit_by: 2027-01-15
source: split verbatim from superseded 2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a on 2026-12-21
status_since: 2026-12-21
---

**Decision:** When a tool call names a file `P`, the server engine `anchored-entries` delivers one block of at most 3 lines (box, key, title) for live box entries anchored at `P`, once per entry per ledger (for main sessions and subagents alike). This proposal tracks only the decoupled S2 delivery-at-edit experiment carried over verbatim from [[2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a]] (whose storage and organization decision is superseded by [[2026-12-21-repo-memories-live-in-the-memories-box-with-agent-chosen]]).

**Experiments:**
- **S2 (built, live measurement in progress).** Built commits (branch `experiments`; SHA and first 12 characters of the stable patch-id):
  - `e469a3cd1` (`4be616b2fd93`): lookup `lifecycle::anchored::anchored_at`.
  - `9d0fd2b61` (`fcb7a0a13f57`): debug-log fix for `anchored_at`.
  - `5d471e3cb` (`7cf5d66149d0`): engine `anchored-entries` and its wiring in `Tool::call_content`.

**Decides when:** S2 decides delivery at the edit only (decoupled from storage migration on 2026-12-14). No rule or threshold is changed by this split.

- **2026-12-08 pre-registered pass rule `(e)` (unchanged):** Over a window of at least 14 days that starts at `2026-12-08 16:00 UTC`, over the `(pair, entry)` combinations at an edit that could have been delivered (the `(a')` set), the share in which the pair read the entry before the edit (`codescout box <box> show <key>` or a `memory` read of the topic), for entries delivered before the edit, minus the same share for entries not delivered, is at least `15` percentage points. Each of the two groups holds at least `150` combinations; with fewer, or with a shorter window, the script prints no ruling and the entry stays `proposed`.
- **Reported, no threshold:** `(a)` and `(a')`, `(c)` reach, `(d)` use.
- **Rule `(b)` and 2026-12-20 blind denominator ruling (unchanged):** The average of rule `(b)` is at most `2048 B` (`2 KB`) per pair, running over the pairs of the window that got at least one delivery, not over all pairs. Reason: it is the cost an agent that receives deliveries pays, and an average over all pairs falls as reach falls, so it would reward delivering to fewer sessions. The ruling was made blind on 2026-12-20 (`s2_live_measure.py` ran at 2026-12-20 19:51 UTC with its `(b)` line filtered out and kept unread in a scratch file until after `600c5c6fe` committed the ruling).
- **What a FAIL of `(e)` means (amendment of 2026-12-27, fixed before `(e)` rules; no threshold changes):** the engine stays as it is, nothing more is built on it, and one test of behaviour decides: [[2026-12-27-does-an-edit-follow-an-anchored-rule-more-often-when-the]]. If that test does not meet its own gate, the engine is turned off. Reason: `(e)` counts opened entries and can fail while delivery helps (next point). Not fully blind: the figures of 2026-12-20 (lift +2.7 points) were known, so a FAIL was the likely result. This is option B of [[2026-12-27-ruling-needed-before-about-2027-01-10-what-a-fail-of-s2-rule]], answered for the operator by their delegate.
- **Limit of the rule:** A pair that reads a file before editing it may be more careful in other ways too, so a lift is evidence of use, not proof that delivery caused it. The read of an entry file by a native tool is not seen, so both shares are floors. Also, a title of `laws` or `adr` is written as a rule, so an agent can use the line without a `show`; rule `(e)` can therefore fail while delivery helps.
- **Recipe:** `python3 -I docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py <repo root> --since '2026-12-08 16:00'`. The earliest ruling by calendar is `2026-12-22 16:00 UTC`.

**Clearing ledger events (2026-11-28 amendment, read from code, unchanged):** Each principal has its own `GuideLedger` ([[2026-11-23-a-subagent-is-a-principal-its-identity-is-the-session-id]]). `emit_anchored_entries` (`src/engines/emitters.rs`) stamps `anchored:<box>/<key>` in `emitted`. Five paths remove it (`src/tools/guide_ledger.rs`, `RearmCause`):
- `Activate` and `PostCompact`: `clear` empties `emitted` (`workspace(post_compact=true)` and `workspace(activate)` on a server with no companion rendezvous reach it).
- `Rekey`: `rekey` empties `emitted` when the ledger now serves another conversation (`/clear`, resume, new session id).
- `Adopt`: a principal that re-adopts its history on disk loses each key the history does not hold.
- `IdleTtl`: `expire_idle` drops each stamp older than the idle TTL (`DEFAULT_IDLE_TTL_SECS = 7200`, two hours, for the anonymous tier).

**Status as of 2026-12-20 (from the blind run and post-ruling read of `5f780a8f6`):**
- Window: `12.2` days, `968` pairs, `1,860` deliveries (`12,431` rows of gone worktrees left out).
- `(e)`: delivered `55/150` combinations (`2` read, `3.6%`), not delivered `105/150` (`1` read, `1.0%`), lift `+2.7` pp (no ruling; at about `4.5` delivered combinations/day, the delivered group reaches `150` around `2027-01-10`).
- `(a)` `28.1%`, `(a')` `34.4%`, `(c)` `450` of `968` pairs (`46.5%`), `(d)` `38` of `450` (`8.4%`).
- `(b)` (read after `600c5c6fe` committed the ruling): `1,727 B` avg over pairs that got at least one delivery (`803 B` all-pairs avg), `650 B` median, `14,201 B` p99 over delivered pairs (`11,576 B` p99 with zeros included; max `45,846 B`). Under the `2048 B` limit, not a ruling until `(e)` rules.

**Post-hoc diagnostic observation (2026-12-20 — NOT a rule change):** `68.5%` of delivered bytes (`771,703 / 1,127,636 B`) came from `docs/superpowers/{specs,plans}`, while boxes-only averaged `726 B` (p99 `6,123 B`, max `11,549 B`). This observation does not alter rule `(e)`, rule `(b)`, or the measurement denominator.

**Scope:** Live delivery of anchored box entries by the `anchored-entries` engine (`src/engines/emitters.rs`) and its measurement window starting `2026-12-08 16:00 UTC`. Not covered: where repo memories are stored or organized (decided in [[2026-12-21-repo-memories-live-in-the-memories-box-with-agent-chosen]]).

**Context:** Prior 14-day measurement ([[2026-12-08-s2-of-the-repo-memories-adr-measured-over-14-days-live-rule]]) led the operator on 2026-12-08 to switch S2 from delivery-rate `(a)` to use-lift `(e)`, and on 2026-12-14 to decouple S2 from storage migration.

**Alternatives considered:**
- Keep S2 inside the superseded 2026-11-23 omnibus proposal. Lost: mixing an accepted storage decision with an open live experiment hides the status of both.
- Close or modify S2 thresholds based on the 2026-12-20 diagnostic. Lost: violates pre-registration; the measurement runs unmodified until `(e)` reaches `150` combinations in both groups.

**Consequences:**
- Now easier: the storage decision (`memories/` box) is cleanly `accepted` while the delivery-at-edit experiment stays `proposed` with its exact pre-registered rules intact.
- Now harder: none beyond tracking the open S2 ruling until ~`2027-01-10`.

**Change scenarios absorbed:** A failure or pass of S2 affects only the `anchored-entries` delivery engine; `memories/` storage stands independently.

**Revisit-when:** When `(e)` reaches at least `150` combinations in both groups (estimated ~`2027-01-10`) or by `revisit_by: 2027-01-15`.

**Unanchored:** a proposal in live measurement (built commits cited above: `e469a3cd1`, `9d0fd2b61`, `5d471e3cb`).
