---
kind: entry
status: done
title: A code comment's scope qualifier was narrower than its phrasing, and it killed a viable design for two turns
closed: 2026-09-14
created: 2026-09-14
entry_kind: friction
status_since: 2026-09-14
archived: 2026-12-01
---

## F-2 — A code comment's scope qualifier was narrower than its phrasing, and it killed a viable design for two turns

**Observed:** 2026-09-14, designing per-subagent guide delivery. I concluded *"the path is
closed — no hook, wire or plugin mechanism can attribute a call to a subagent"* and
recommended dropping the hook-injection option entirely. That conclusion was wrong, and it
stood for two turns until measured.

**When:** Deciding whether the companion could supply a principal id, having just verified
that `PreToolUse` can rewrite tool input (`explore-inject.mjs` uses
`hookSpecificOutput.updatedInput` in production).

**Expected (from the source):** `hooks/lib.mjs` in `codescout-companion` states:

> *"Tool-lifecycle payloads (PreToolUse/PostToolUse with matcher Agent) carry tool_use_id
> and NO agent_id, so a hook wired to the wrong event has nothing to key on."*

I read that as a general claim about `PreToolUse`, concluded the only event that can carry
data into a call has no identity to carry, and declared the option dead.

**Got (measured):** a subagent's `PreToolUse` payload carries **`agent_id` AND
`agent_type`**. The parent's carries neither — absent, not empty. Measured over 10 grep
calls across 4 subagents, 1 parent and 1 peer session, with each call self-labelled via its
grep pattern as an independent control.

**Probable cause:** the sentence is **true and narrower than it reads**. *"with matcher
Agent"* scopes it to the hook firing on the **Agent tool call itself** — issued by the
parent, at dispatch, when no agent exists yet. Correct. It says nothing about `PreToolUse`
on a tool called *from inside* an already-running subagent, which is the case the design
needed. The qualifier is a parenthetical in the middle of a sentence whose subject is
"Tool-lifecycle payloads", so the general reading is the one a reader arrives at.

What makes it expensive rather than merely wrong: the comment is unusually
*well-earned* — it sits on a structural gate (`agentIdOrComplain`, `MISWIRED_MARKER`)
built after a week of silent mis-wiring, and cites its own archived bug file. Its
credibility is exactly why I did not probe behind it. A weaker comment would have been
tested.

**Workaround:** none needed — the probe settled it. Design reinstated, and the withdrawn
option is now the recommended one.

**Severity:** high — no tool call failed and nothing red. The cost was an architectural
recommendation to *stop pursuing the only workable mechanism*, plus a fully-specified
alternative design (bracket-scoped ledger with an in-flight set and a concurrency detector)
invented solely to route around a field that was already on every call. Had it shipped, it
would have been substantial machinery solving a non-problem.

**Status:** fixed-verified — reversed by direct measurement before anything was built.

**Valid:** dated 2026-09-14

**Rests on:** the probe capture in this session's scratchpad
(`pretooluse-payloads.jsonl`, 13 rows) and the quoted comment as it reads today. If the
comment is later re-scoped, this entry records why it needed to be.

**Fix idea / Pointer:** the repair is in `codescout-companion`, not here — move the scope
qualifier to the front of the claim, e.g. *"PreToolUse on the Agent tool itself carries no
agent_id (the agent does not exist yet); PreToolUse on a tool called from INSIDE a running
subagent does carry it."* Two sentences instead of a parenthetical. Cross-repo, so filed
here as friction rather than as a codescout bug file.

**Index row:** | F-2 | 2026-09-14 | high | plan-prose | fixed-verified | A code comment's scope qualifier was narrower than its phrasing, and it killed a viable design for two turns |
