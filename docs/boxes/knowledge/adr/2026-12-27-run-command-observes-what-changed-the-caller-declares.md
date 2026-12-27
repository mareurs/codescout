---
kind: entry
status: accepted
title: run_command observes what changed; the caller declares nothing
confidence: med
created: 2026-12-27
entry_kind: decision
log:
- '2026-12-27 accepted created codescout:ad5e0942-a8e5-49f6-b478-80972e2b1e72'
source: operator approval 2026-12-28 of an Opus proposal
status_since: 2026-12-27
anchors:
- src/tools/run_command/observe.rs#may_observe sha256:84769657fa42e192a018a722f44a00d0d3e6819788170a71e45199efefe21170
- src/tools/run_command/observe.rs#begin sha256:d9768f040d61ef5cdf978911d199f2c6f715842df756d408aadb6ce4123ef1ab
---

**Decision:** The server observes what a `run_command` call changed, for every foreground command it can see, and the caller declares nothing: `effect` leaves the input schema. `effect: "read"`, sent anyway, still means "take no snapshot".

**Scope:** The `effect` key of `run_command`, the two `git status` snapshots around a foreground command, and what `usage.db` holds about them. It replaces the part of the operator ruling of 2026-09-24 that had the caller declare a class and the server observe only calls declared `read` (`docs/issues/archive/2026-09-24-residual-run-command-observed-effect-class.md`). It keeps the rest of that ruling: `run_command` takes no write lock (`docs/issues/archive/2026-09-20-run-command-never-overrides-is-write.md`), and a changed tree is reported as "changed during the command", never as "this command wrote". Not covered: background jobs, buffer queries and calls without a session, which are not observed.

**Context:** Measured 2026-12-28.
- Agents sent `effect` in 55% of 23,400 `run_command` calls since 2026-12-14 (`.codescout/usage.db`). It cost 180 characters of `tools/list` and a choice on each call.
- It enforced nothing. No code in codescout or in its sibling repositories reads `effect_class` or `observed_changed`.
- The declarations were honest. 99 of 9,520 observed `read` calls saw the tree change, and the rate follows the duration (0.3% under 1 s, 2.7% at 1-10 s, 7.2% at 10-60 s, 18.6% over 60 s), which is what edits of peer sessions produce. So the telemetry has answered its question.
- `7fa866930` (2026-12-27) already took snapshots around commands declared `write`, for the live overlay. Two snapshot types answered nearly the same question.

**Alternatives considered:**
- Keep the parameter, or shorten its text. Lost: the choice stays on every call, for telemetry that nobody reads.
- Remove only the telemetry and keep the opt-out in the schema. Lost: it keeps the full schema cost.
- Infer a read from the command text. Lost: 14 of the 99 changed calls are read-only by text; the noise comes from waits, tests and scripts. It adds a shell classifier to save about 70 ms a call.
- Accept the key and ignore it. Lost: an accepted key that no code reads is a silent no-op, which `every_accepted_undeclared_key_is_read_and_is_not_declared` refuses, and a long wait would have no opt-out.

**Consequences:**
- Now easier: one snapshot type and one path; a shell write that the caller called a read is visible to peers; `observed_changed` covers most foreground calls; no refusal for an unknown `effect`.
- Now harder: a long command can be named for a file that a peer changed with its shell or a native tool meanwhile. A file that a peer writes with codescout's own tools stays the peer's. About 16% more foreground seconds are exposed to this than before. `observed_changed` changes meaning (no HEAD move, needs a session, follows `cd`), so a query must split on `codescout_sha`; `effect_class` is NULL from this build on.

**Change scenarios absorbed:** a new kind of shell write needs no new declaration; a client that still sends `effect` keeps working.

**Revisit-when:** `S2_KG_DELIVERY_ENABLED` (`src/librarian/kg/delivery.rs`) becomes true, because a false overlay row would then take room in a block that agents read at each file; or a peer reports a false row. First remedy: record nothing for commands over 60 s, which hold about 90% of the exposure.

**Evidence:** `src/tools/run_command/observe.rs` (`may_observe`, `begin`, `Observation::finish`); tests `effect_read_opts_out_of_the_observation` and `a_wait_is_not_named_for_the_file_a_peer_creates_meanwhile`.
