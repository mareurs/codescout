---
kind: entry
status: recorded
title: 'T-24: A `git log -S` zero that was about to overturn a peer''s dated claim'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-24
**Tool:** run_command
**Verdict:** debatable
**Session:** 2c518eb6
**Summary:** Reviewing a peer session's guide fix which asserted 'wc came off the blocked list on 2026-08-16', ran `git log -S 'wc|stat' --format=... -- src/util/path_security.rs` and got exit 0 with no output. -S is a literal-string pickaxe: without --pickaxe-regex the alternation is searched as the five-character string 'wc|stat', which appears nowhere. The empty result was a fact about the regex, not about the history, and was one step from reporting the peer's claim as unsupported. Re-run correctly as `git log -3 --pickaxe-regex -S '\bwc\b'` found be4a679b, 2026-08-16, 'fix(il3): stop blocking wc on source' — the claim was exactly right. Kin to [[2026-11-25-t-19-a-limit-turned-none-of-these-into-none-exist:T-19]] with the failure one layer earlier: [[2026-11-25-t-19-a-limit-turned-none-of-these-into-none-exist:T-19]]'s zero came from a limit, this one from syntax, and both are indistinguishable from a substantive zero at the call site. No tool fix applies — git log -S behaving literally is correct and documented.
**Prompt gap:** The rule, with its risk multiplier named: a zero that would let you overturn another agent's specific, dated, falsifiable claim earns one confirming query in a different shape before the conclusion — because the cost of being wrong is not a re-run, it is a wrong correction entered into the record.

### T-24 — A `git log -S` zero that was about to overturn a peer's dated claim

**Tool:** `run_command` · **Verdict:** debatable · **Session:** `2c518eb6`

Reviewing a peer session's guide fix, which asserted *"`wc` came off the blocked list on
2026-08-16"*. To check it I ran:

```
git log -S 'wc|stat' --format=… -- src/util/path_security.rs
```

Exit 0, no output. **`-S` is a literal-string pickaxe** — without `--pickaxe-regex` the
alternation is searched as the five-character string `wc|stat`, which appears nowhere. The
empty result was a fact about my regex, not about the history, and I was one step from
reporting the peer's claim as unsupported.

Re-run in the correct shape:

```
git log -3 --pickaxe-regex -S '\bwc\b' -- src/util/path_security.rs
→ be4a679b 2026-08-16 fix(il3): stop blocking wc on source — it returns a count, not content
```

Their claim was exactly right.

Kin to **[[2026-11-25-t-19-a-limit-turned-none-of-these-into-none-exist:T-19]]**, with the failure one layer earlier: [[2026-11-25-t-19-a-limit-turned-none-of-these-into-none-exist:T-19]]'s zero came from a *limit*, this
one from *syntax*, and both are indistinguishable from a substantive zero at the call site.
No tool fix applies — `git log -S` behaving literally is correct and documented.

**The rule, with its risk multiplier named:** this zero was about to be used to *contradict
another agent's specific, dated, falsifiable claim*. A zero that would let you overturn
someone else's measurement earns one confirming query in a different shape before the
conclusion — because the cost of being wrong is not a re-run, it is a wrong correction
entered into the record.
