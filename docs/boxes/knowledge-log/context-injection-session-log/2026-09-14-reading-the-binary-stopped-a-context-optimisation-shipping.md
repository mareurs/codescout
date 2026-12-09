---
kind: entry
status: done
title: reading the binary stopped a context optimisation shipping as a permission bypass
closed: 2026-09-14
created: 2026-09-14
entry_kind: win
status_since: 2026-09-14
archived: 2026-12-01
---

## W-4 — reading the binary stopped a context optimisation shipping as a permission bypass

**Valid:** dated 2026-09-14

**Status:** validated

**Observed:** The disposable prototype that produced the [[knowledge-log-context-injection-session-log:W-3]] precision
measurement emitted `permissionDecision: 'allow'` alongside `updatedInput`. The
permanent hook was about to inherit it by copying, and a sibling hook
(`explore-inject.mjs`) sets the same pair — so both precedent and working
evidence pointed at keeping it.

Asking *what proposition does that evidence prove* stopped the copy. The
prototype's success showed **the stamp landed**. It could not distinguish that
from "the stamp landed *and* I disabled the permission prompt", because that
session's permission mode made the two worlds produce identical output. A
confirming result from an instrument that cannot express the failure is not
evidence about the failure.

**Resolved against the shipped binary, not the docs.** `docs.claude.com` lists
the field but never states whether `updatedInput` applies independently, and two
fetches truncated before the `#pretooluse` and `#decision-control` sections.
Grepping Claude Code 2.1.270 settles it three ways:

- the schema declares `permissionDecision` / `permissionDecisionReason` /
  `updatedInput` / `additionalContext` as four **independent** `.optional()`s;
- both composition paths attach `updatedInput` without consulting the decision —
  `O = deny?{…}:ask?{…}:allow?{allow:!0}:{}; if(d) O.updatedInput = d;` and the
  same shape in `hxo()`;
- the precedence map `{deny:3, ask:2, allow:1, none:0}` makes "no decision" a
  real state one rank **below** allow.

In-repo corroboration from an independent source: `lib.mjs::contextPreToolUse`
already emits a PreToolUse `hookSpecificOutput` with no `permissionDecision`, and
the call proceeds.

**Counterfactual — what copying would have cost.** The prototype was scoped to
one session id and matched whatever it was pointed at. The permanent hook matches
`mcp__codescout__.*`: **every** codescout tool, `run_command` and `edit_code`
included. Carrying `allow` there would have auto-approved every tool call any
subagent makes, and outranked every hook that correctly stays silent — the docs
are explicit that silence does not approve while `allow` does. A context-window
optimisation would have shipped as a permission bypass, in a plugin that is
always active in this checkout and installed across three profiles.

Nothing in the test suite as first drafted would have caught it either: the stamp
lands correctly in both worlds, so every predicate assertion stays green. Only
asserting the **absence** discriminates, which is why
`no-permission-decision` / `no-permission-reason` exist and are mutation-verified
([[knowledge-log-context-injection-session-log:F-7]] records how that verification nearly lied).

**Rests on:** Claude Code 2.1.270's hook dispatcher. The field is undocumented in
this respect, so a future version could couple them; the test reds if the
emitted shape ever changes, which is the part that does not decay.

**Index row:** | W-4 | 2026-09-14 | high | ask what proposition a confirming result proves before copying the thing that produced it | `permissionDecision:'allow'` would have shipped on a matcher covering every codescout tool, auto-approving every subagent `run_command` and `edit_code` | validated |
