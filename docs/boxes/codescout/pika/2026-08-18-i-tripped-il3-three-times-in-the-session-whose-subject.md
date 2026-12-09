---
kind: entry
status: open
title: I tripped IL3 three times in the session whose subject matter was IL3
created: 2026-08-18
entry_kind: friction
status_since: 2026-11-25
---

### U-48 — I tripped IL3 three times in the session whose subject matter was IL3

**Observed:** 2026-08-18, in a session that fixed the IL3 warn-hook ([[codescout-usage-frictions-2026-q2:U-44]]), rewrote the IL3 row in `docs/architecture/companion-plugin.md`, and put the rule into two guides. Three of my own calls were refused by that same gate: `cargo clippy ... 2>&1 | tail -5`, `git -C <repo> check-ignore -v <paths> 2>&1 | head`, and `cargo rb 2>&1 | tail -3`.

**Got:** all three are **true positives**. The gate was right every time, the rule was in context every time, and I had just finished writing prose about it.

**Why this is a friction entry and not a confession.** It is a field replication of [[2026-11-25-a-24-iron-law-refusals-teach-the-call-not-the-predicate-96:A-24]] on a sample of one agent: [[2026-11-25-a-24-iron-law-refusals-teach-the-call-not-the-predicate-96:A-24]] measured immediate compliance at 96% against **per-session repeat of 47% for `il3_pipe` and 71% for `il1`** — agents obey every refusal and still cannot predict the next one, because the message teaches the CALL and not the PREDICATE. My three slips are that shape exactly. Each refusal was obeyed correctly and immediately; none made the next pipe predictable.

The three share a form worth naming: **each was a convenience trim appended to a long-output build or git command** (`| tail -3`, `| head`) reached for to keep the response small — the exact habit `@cmd_*` buffers exist to replace. Knowing the rule as prose is evidently a different representation from applying it while composing a command.

**Cost:** three wasted round-trips and no wrong output, since IL3 denies rather than warns. The evidential cost is larger: an agent that has just authored the rule is not a clean subject for judging whether the rule is learnable, so my own compliance is not evidence about the surface.

**Fix idea:** none for the gate — it works. This belongs with [[2026-11-25-a-24-iron-law-refusals-teach-the-call-not-the-predicate-96:A-24]]'s finding that the refusal should name the predicate, not just the call. Worth citing there as the n=1 in-the-wild replication.

**Status:** open — evidence for [[2026-11-25-a-24-iron-law-refusals-teach-the-call-not-the-predicate-96:A-24]], no independent fix.

---
