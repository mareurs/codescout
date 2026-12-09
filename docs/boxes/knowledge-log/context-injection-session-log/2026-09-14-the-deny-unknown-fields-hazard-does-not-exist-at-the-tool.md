---
kind: entry
status: done
title: The deny_unknown_fields hazard does not exist at the tool surface — 42 occurrences read as 42 gates
closed: 2026-09-14
created: 2026-09-14
entry_kind: friction
status_since: 2026-11-04
archived: 2026-12-01
---

## F-5 — The deny_unknown_fields hazard does not exist at the tool surface — 42 occurrences read as 42 gates

**Observed:** 2026-09-14, writing the test [[knowledge-log-context-injection-session-log:F-4]] said would settle its one
inferred-not-measured link. The test's **control** failed, which is the finding: the
premise was false, and three documents asserted it.

**When:** Immediately after `b43e3702`. [[knowledge-log-context-injection-session-log:F-4]] had named the weak link honestly — *"read
from the derive sites, not executed"* — and the first attempt to execute it inverted it.

**Expected:** that an injected top-level key reaching a librarian tool would be REFUSED,
because `deny_unknown_fields` appears at 42 sites concentrated there. That claim is in
`PRINCIPAL_ARG_KEY`'s doc comment, in `call_tool_inner`'s comment, in
`docs/boxes/knowledge/adr/2026-11-23-a-subagent-is-a-principal-its-identity-is-the-session-id.md (deleted; git log --all -- docs/boxes/knowledge/adr/2026-11-23-a-subagent-is-a-principal-its-identity-is-the-session-id.md finds it)` (*"the strip point is forced"*), and
is [[knowledge-log-context-injection-session-log:F-4]]'s whole hazard.

**Got:** it is silently ignored. Two measurements through `call_tool_inner`:

- `doc(action="find", kind="tracker", totallyUnknownField="x")` → returns normally,
  `count: 0`.
- `doc(action="event_create", …, totallyUnknownField="x")` → reaches the **database**
  (`FOREIGN KEY constraint failed` on a bogus id). Deserialization never objected.

**Probable cause — and it was already written down where I did not look.**
`event_create.rs`'s own doc comment says `deny_unknown_fields` *"is safe HERE while
being unavailable on the shared `doc` schema"*: the dispatcher passes the shared
argument blob straight down, so `action` and every sibling action's key would arrive as
unknown fields. `param_probe`'s module doc records the attribute being tried once and
**breaking every `doc(update)` call**. And `event_create::Args` receives a fresh map
from `flatten_event_args`, not the top-level blob, so a stray top-level key never
reaches the strict type at all.

So my 42 was a count of **occurrences** read as a count of **tool-input gates**. They
are config structs and nested arg types. This is `CLAUDE.md` § *Testing Discipline*'s
*"a count of a defect population must arrive with its unit or not at all"* — I had the
number and not the unit, and the number was doing load-bearing work in an ADR.

**Workaround / corrections made:**

- The test is **deleted**, not weakened. Its premise was the control; without a live
  tool-input struct that rejects unknown top-level keys, the control cannot exist and
  the remainder would assert only that a stamped call behaves like an unstamped one —
  satisfied equally by stripping and by ignoring, which is the monotone trap.
- `PRINCIPAL_ARG_KEY` and `call_tool_inner` now state the strip as **hygiene and defence
  in depth**: an internal routing key has no business in a tool's input, and a tool that
  tightens its schema later should not turn the companion into a breaking change.
- `a_malformed_principal_is_still_stripped_so_it_cannot_refuse_a_tool_call` renamed —
  its tail asserted the falsified claim.
- The direct removal assertion in
  `a_principal_token_is_taken_and_removed_from_the_arguments` is unaffected and remains
  the real coverage: it checks the key is gone from the `Value`, which is observable and
  true regardless of what any deserializer would have done.

**Severity:** high — nothing broke, and that is the point. A false premise had reached an
ADR, two code comments and a tracker entry, and it would have been quoted forward by
every reader of any of them. [[knowledge-log-context-injection-session-log:F-4]]'s hazard is materially smaller than filed.

**Status:** fixed-verified (2026-11-04) — the ADR's strip-point bullet now carries the corrected form ("**Corrected 2026-09-14** — this bullet originally read …", `docs/boxes/knowledge/adr/2026-11-23-a-subagent-is-a-principal-its-identity-is-the-session-id.md (deleted; git log --all -- docs/boxes/knowledge/adr/2026-11-23-a-subagent-is-a-principal-its-identity-is-the-session-id.md finds it)`, line 153) and [[knowledge-log-context-injection-session-log:F-4]] is `superseded` by this entry. Re-checked during the `F-19` audit. Was: open — [[knowledge-log-context-injection-session-log:F-4]] and the ADR still carry the overstated form; corrected in code
only so far.

**Valid:** dated 2026-09-14

**Rests on:** two live calls through `call_tool_inner` on this build, plus
`event_create.rs`'s and `param_probe`'s own doc comments. It does **not** establish that
NO tool anywhere rejects an unknown top-level key — only that the two `doc` actions
tested do not, and that `doc`'s dispatcher structurally cannot.

**Fix idea / Pointer:** correct [[knowledge-log-context-injection-session-log:F-4]]'s severity and the ADR's *"the strip point is
forced"* paragraph. The strip point is still right — `call_tool_inner` is the only site
that sees every call — but it is forced by *"one site, every call"*, not by a refusal
that does not happen.

**Index row:** | F-5 | 2026-09-14 | high | plan-prose | fixed-verified | The deny_unknown_fields hazard does not exist at the tool surface — 42 occurrences read as 42 gates |
